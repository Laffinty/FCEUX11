# FCEUX11 — datalatch 一族（mapper 2/3/7/13）全量移植 Rust · 构建计划

> **STATUS: 已收口归档（2026-12-08 立项 r1 → 2026-12-12 r15 收口；内容冻结）** ——
> 业主已裁决 §二.4 的三个方案点（r2：Q1=C · Q2=同批 · Q3=全局一个开关）。
> **P0 / P1 / P2 / P3 / P4 / P5 全部完成**：P4 已删 legacy C++ 实现与临时后端开关，
> 七条腿在删除后复核仍全部变红；**P5 = 本计划移入 `docs/history/plans/`（内容冻结）+
> `CHANGELOG.md` 的 `[Unreleased]` 段 + `AGENTS.md` 治理文档表一行**。
> **版本号不动**（业主另行决定）；**push / tag 待业主明示**。
> **坐标口径**：立项时按 `main` @ `4219b80`（v2.1.0 发布收口提交）读码，2026-12-08 实测；
> **收口坐标 `main` @ `0cf0f03`**（P4 删除提交）+ r15 归档提交。
> **前置成果**：mapper 0（NROM）全量移植已完成并随 v2.1.0 发布
> （`docs/history/plans/FCEUX11-mapper0-Rust全量移植-构建计划-2026-12-06.md`），
> 本批**完全复用**其 crate / C ABI / plan op 表 / 冻结指纹 / 变异腿范式。
> **权威规范**：NESdev 四个 mapper 的专页**尚未取得**（Cloudflare 403，见 §8.1）。
> 本批不依赖它 —— parity 目标是**现有 C++ 行为**，权威页只作交叉核对，可在 P4 前补齐。

---

## 〇、定位与范围

| 项 | 内容 | 现状 |
|---|---|---|
| **G1** | mapper 2 UNROM / 3 CNROM / 7 ANROM / 13 CPROM 的**映射语义、latch 状态、WRAM 所有权、生命周期、状态快照**全部由 Rust 持有 | 今天全在 `src/boards/datalatch.cpp:29-233` |
| **G2** | 过渡期两套实现**同时在二进制里**，装载时按后端选择，默认 C++ | 今天只有 C++ |
| **G3** | 行为**逐字节等价**：17 字节状态体、存档块、帧输出、电池存档、bus conflict | 基线待 P0 冻结（§四 P0） |
| **G4** | 并存期结束后删除这四个 mapper 的 C++ 实现与临时开关，符号名保留 | 未开工 |

**成功长什么样**：`SDL.MapperBackend`-等价开关的 legacy 档与 rust 档在四板 × 冻结指纹上
逐字节一致；`grep -c "Latch_Init(" src/boards/datalatch.cpp` 从 **30 → 26**（只少这四个，
其余 26 块板一字不动）；`grep "fceux11_mapper_latch_" src/` 只命中**一个** C++ 文件；
新增 ≥4 条变异腿证明新门禁有牙。

**明确排除**：

- **不改任何金标/期望值**：`tests/fixtures/golden_mapper/*.bin`、
  `tests/fixtures/golden_savestate_hashes.json`、`tests/tests.json` 的冻结基线。
  本批出现漂移一律视为**实现错**，不是"更新基线"。
- **不动其余 26 个共用 `Latch_Init` 的板**（§1.2 全名单）。
- **不动 `addrlatch.cpp`** —— 它有**自己独立的一份** `Latch_Init` 与静态量，与本族无关。
- **不修 C++ 的 `// 21 bytes` 注释错误**（§8.2 登记项；属"顺手修正"，parity 口径下只登记）。
- **不"按 NESdev 规范修正"任何行为** —— 见 §0.1。
- 不做性能优化、不改版本号、不动 F11QA 期望值文件。
- **push / tag / 建分支**：须业主另行明示。

### 0.1 parity-first（不可协商的底线）

本批的迁移目标是**与今天的 C++ 实现逐字节一致**，不是"按 NESdev 规范更正确"。
任何"顺手修正"（例如 `CPROMSync` 的 `setchr4(0x0000,0)` 看起来可疑、
`ANROMSync` 的镜像位、`Latch_Init` 的 `reserve(21)` 与实长 17 不符）
**一律视为回归**，只登记不改（§8.2）。

唯一例外是**已证实的、会实际破坏运行**的缺陷 —— 本批目前**没有**发现这类，
若 P3 阶段发现，须单独裁决并单独提交。

---

## 一、事实底座（全部实测，2026-12-08）

### 1.1 四个 sync 函数的逐条动作

（`src/boards/datalatch.cpp`）

| mapper | 函数 | 坐标 | 动作（逐条） |
|---|---|---|---|
| **2 UNROM** | `UNROMSync` | `:150-161` | `setprg16(0x8000, latche)`；`setprg16(0xc000, ~0)`；`setchr8(0)` |
| **3 CNROM** | `CNROMSync` | `:169-173` | `setchr8(latche)`；`setprg32(0x8000, 0)`；`setprg8r(0x10, 0x6000, 0)` |
| **7 ANROM** | `ANROMSync` | `:181-185` | `setprg32(0x8000, latche & 0xF)`；`setmirror(MI_0 + ((latche>>4)&1))`；`setchr8(0)` |
| **13 CPROM** | `CPROMSync` | `:225-229` | `setchr4(0x0000, 0)`；`setchr4(0x1000, latche & 3)`；`setprg32(0x8000, 0)` |

`MI_0 = static_cast<int>(fceu11::MirrorMode::Mode0) = 2`（`src/cart.h:158` +
`src/cart_class.h:88-93`）⇒ ANROM 的镜像实参是 **2 或 3**（`MI_0` / `MI_1`）。

四个 `Init`（`:163` / `:175` / `:192` / `:231`）全部走同一个 `Latch_Init`：

```cpp
Latch_Init(info, SYNC, init=0, adr0=0x8000, adr1=0xFFFF, wram, busc);
// UNROM : wram=0, busc = ines2 && submapper == 2
// CNROM : wram=1, busc = ines2 && submapper == 2
// ANROM : wram=1, busc = 0
// CPROM : wram=0, busc = 0
```

### 1.2 共享机制的真实边界（**纠正先前"约 11 个"的记录**）

`src/boards/datalatch.cpp` 自己的 `Latch_Init`（`:68-130`）被**本文件内 30 处**调用：

> 2 · 3 · 7 · 13 · 8 · 11 · 144 · 29 · 38 · MHROM · 70 · 78 · 86 · 87 · 89 ·
> SUNSOFT_UNROM(89/93) · 94 · 97 · 101 · 107 · 113 · 140 · 152 · 180 · 184 ·
> 203 · 240 · 241 · BMCA65AS · BMC11160

（mapper 218 有自己的 `Mapper218_Power`，**不**走 `Latch_Init`。）

⇒ 本批只摘走 **4** 个（2/3/7/13），**其余 26 个一字不动**。

共享静态量（`:29-35`）的其它读者（**绝不能删**）：

| 量 | 其它读者 |
|---|---|
| `latche` | 26 个板的 sync 函数 + 26 个 Cart 子类的 `save_mapper_state()` |
| `latcheinit` | `LatchPower` |
| `bus_conflict` | `LatchWrite` |
| `addrreg0/1` | `LatchPower`（写窗口） |
| `WSync` | `LatchPower` / `LatchWrite` / `StateRestore` |
| `WRAM` / `WRAM_owner` / `WRAMSIZE` | `LatchPower` / `LatchClose` / `Latch_Init` |
| `submapper` | **`M78Sync`（`:289`）会读** —— 不是死变量 |

⚠️ **`src/boards/addrlatch.cpp` 是另一份完全独立的 `Latch_Init`**（`:65`，自己的
`latche` 于 `:24`），与本族**毫无关系**，本批不碰。

### 1.3 状态体：**实测 17 字节**（注释写 21 是错的）

`src/boards/datalatch.cpp:593-650`，四个 Cart 子类的 `save_mapper_state()`：

```
[0] mapper 号      : 0x02 / 0x03 / 0x07 / 0x0D
[1] mirror 字节     : UNROM = 依 mirror_raw() (0→0x00, 1→0x01, else 0xFF)
                      CNROM = 0x00, ANROM = 0xFF, CPROM = 0x00
[2] wram_size & 0xFF      : UNROM = 头字段, 其余三块 = 0x00
[3] battery_wram & 0xFF   : UNROM = 头字段, 其余三块 = 0x00
[4..7]  0x00 × 4
[8]     latche
[9..16] 0x00 × 8
```

⇒ **17 字节**。`out.reserve(21)` 只是**容量**，`return out; // 21 bytes` 是**注释错误**
（§8.2 登记）。

金标实测（`tests/fixtures/golden_mapper/`）：

| 文件 | 字节数 | 拆解 |
|---|---|---|
| `nrom.bin` | 32 | 16 头 + **16** 体（mapper 0） |
| `uxrom.bin` / `cnrom.bin` / `axrom.bin` / `cprom.bin` | **33** | 16 头 + **17** 体 |

头格式：magic 8 + version 4 + body_size 4（`f11qa::runner::test_helpers::GOLDEN_HEADER_SIZE`）。

### 1.4 存档标签与**分支不对称**（最容易踩的一处）

`Latch_Init`（`:81-129`）：

| 分支 | WRAM 分配 | `SetupCartPRGMapping(0x10,…)` | `addSaveGameBuf` | `AddExState("WRAM")` | `AddExState("LATC")` | init 期总线效果 |
|---|---|---|---|---|---|---|
| **iNES2**（`:83-115`） | 8192 | 有 | `if (battery_wram_size)` → `(WRAM, 8192)` | **无** | 有 | `SetReadHandler(0x6000,0x7FFF,CartBR)`；`SetWriteHandler(0x6000,0x7FFF,CartBW)`；`setprg8r(0x10,0x6000,0)` |
| **非 iNES2**（`:116-126`） | 8192 | 有 | `if (battery)` → `(WRAM, 8192)` | **有** `(WRAM,8192)` | 有 | 无 |

⇒ **iNES2 存档里没有 "WRAM" 块**，非 iNES2 有。Rust 路径必须**逐字复刻这个分叉**，
否则存档布局不同 ⇒ 老存档读不进来、新存档与 legacy 不兼容。

`AddExState(&latche, 1, 0, "LATC")` 注册的是**那个静态变量的地址** ⇒ 读档时
FCEUX 直接把存档里的 1 字节写回 live `latche`。Rust 路径必须注册**等价的 live 缓冲**
（Rust 上下文里的 latch 字节的稳定地址），不能注册副本（否则读档后映射不重放）。

### 1.5 iNES 2.0 强制 `wram=1`

`Latch_Init:78-80`：

```cpp
if (info->ines2)
    if (info->battery_wram_size + info->wram_size > 0)
        wram = 1;
```

字段来源已实测确认：`src/ines.cpp:114-118` 把 iNES 头解析结果写进 `Cart`
（`set_wram_size` / `set_battery_wram_size` / `set_ines2` / `set_submapper` /
`set_mirror`），`CartInfo` 侧同名字段由 loader 同步。

⇒ **UNROM（wram 参数为 0）在 iNES2 头声明了 PRG-RAM 时会拿到 8K WRAM**。
Rust 侧必须复刻这条 iNES2 规则（它不是四块板各自的属性，是**共享规则**）。

### 1.6 bus conflict 的读时序

`LatchWrite`（`:37-44`）：

```cpp
if (bus_conflict) latche = V & CartBR(A);   // ① 先用【旧】映射读总线
else              latche = V;
WSync();                                     // ② 再应用【新】映射
```

**顺序不可交换**：① 必须在 ② 之前。Rust 不读总线 ⇒ C++ 侧必须先取 `bus_value`，
再交给 Rust 算 `latche`，最后应用 Rust 给出的 plan。

`CartBR` 可在写处理器里安全调用 —— `src/cart.cpp:100-105` 只做
`g_bus.page()[A>>11]` 取指针 + `p[A]` 读字节 + 一个预取提示，**无写路径重入**。

⚠️ **只有 `bus_conflict` 为真时才读总线**。否则非冲突路径会多一次总线读
（含预取副作用）⇒ 与 legacy 不等价。冲突开关由 **Rust 决定**（`ines2 && submapper==2`
且该板支持冲突），C++ 只**记住** Rust 在 create 时回传的值，不自己重算。

### 1.7 `LatchPower` 的动作与顺序（`:46-57`）

```
latche = latcheinit;
WSync();                                        // sync 动作（§1.1）
if (WRAM) {
    SetReadHandler(0x6000, 0xFFFF, CartBR);     // 注意：0x6000-0xFFFF
    SetWriteHandler(0x6000, 0x7FFF, CartBW);
    FCEU_CheatAddRAM(WRAMSIZE >> 10, 0x6000, WRAM);
} else {
    SetReadHandler(0x8000, 0xFFFF, CartBR);
}
SetWriteHandler(addrreg0, addrreg1, LatchWrite);   // 最后装 ⇒ 覆盖窗口内的其它写处理
```

⇒ Rust 侧需要**两个阶段**的 plan：
- **init 期**（对应 `Latch_Init` 的总线效果）：**仅 iNES2 分支**有（§1.4 表末列）；
- **power 期**（对应 `LatchPower`）：sync + handler 安装 + cheat RAM。

### 1.8 `GameStateRestore`（读档后重放）

`Latch_Init:76` 设 `GameStateRestore = StateRestore`，`StateRestore`（`:64-66`）
只做 `WSync()` —— 即**用当前 latche 重放一次映射**（不是重置成 `latcheinit`）。

Rust 路径必须自己接这个钩子 ⇒ 需要一个**独立于 power** 的 resync 入口
（power 会把 `latche` 复位成 `latcheinit`，resync 不会）。**漏掉这一条 = 读档后映射不重放**。

### 1.9 plan op 表覆盖度（好消息）

现有 op 表（`src/rust/crates/fceux11-mapper/src/plan.rs:23-50`）已覆盖四板所需：

| 需求 | op kind |
|---|---|
| `setprg16` / `setprg32` | 3 / 4 |
| `setchr4` / `setchr8` | 6 / 7 |
| `setmirror` | 8 |
| `setprg8r(0x10,0x6000,0)` | 2 |
| `SetReadHandler` / `SetWriteHandler` | 11 / 12 |
| `FCEU_CheatAddRAM` | 13 |

⇒ **本批不需要新增 op kind**，冻结的 1..13 编号一字不动（§六 守卫 G3）。

⚠️ 但 op 表里 `HANDLER_CART_BR = 0` 与 `HANDLER_CART_BW = 0` **同为 0**
（`plan.rs:53-55`），执行器目前靠"kind 决定用哪个函数"、`aux != 0` 即报错
（`src/mapper0_rust.cpp:96-110`）。本批需要**第三个写处理器**（Rust 版 latch 写处理器）
⇒ 必须新增 handler id。**做法**：新增 `HANDLER_LATCH_WRITE = 1`，
`InstallWrite` 的 `aux` 语义扩为 `0=CartBW` / `1=LatchWrite`；
**`HANDLER_CART_BR/BW` 的既有取值 0 保持不变**（mapper 0 的 ABI 不受影响）。

`MAX_PLAN_OPS = 16`；power 期最多 7 个 op（sync 3 + read 1 + write 1 + cheat 1 + write 1），
init 期最多 3 个 ⇒ **容量充裕**。

### 1.10 现有门禁资产（全部现成）

| 资产 | 位置 | 覆盖 |
|---|---|---|
| 175 案 mapper 状态体逐字节比对（Rust 重写版） | `src/rust/crates/f11qa/src/runner/mapper_byte_diff.rs` | **已含 uxrom / cnrom / axrom / cprom 四条**（`:63-71`） |
| 冻结指纹范式 | `tests/f11qa/boards/mapper0_golden_test.cpp` | mapper 0 的逐帧/窗口/状态/存档四维 |
| 临时 iNES ROM 合成范式 | `tests/f11qa/boards/mapper210_mirror_test.cpp` | 写临时 ROM + `LoadGame` + `X6502_DMW` |
| 语料 fixture | `tests/fixtures/mapper_{uxrom,cnrom,axrom,cprom}.nes` | 四个各一 |

⇒ **P0 不需要新语料**，只需要一个新指纹文件 + 一个新 ctest 项。

### 1.11 既有门禁的盲区（本批必须自己补）

1. `mapper_byte_diff` 只比对**状态体**，不比对**总线效果**（PRG/CHR 窗口、镜像）。
2. `mapper_byte_diff` 的 175 案是 **iNES 1.0** fixture ⇒ 覆盖不到
   **iNES2 分支**（§1.4 的 "WRAM" 标签分叉、iNES2 强制 WRAM、bus conflict）。
3. 现有 175 案里**没有** bus conflict 用例。

⇒ P0 的冻结指纹必须**自己合成 iNES2 头**的用例（用 `mapper210_mirror_test` 的手法）。

### 1.11b P0 的冻结基线设计（r2 实测确定）

**新门禁**：`tests/f11qa/boards/mapper_latch_golden_test.cpp` + ctest 项
`mapper_latch_golden_test` + 指纹文件 `tests/fixtures/golden_mapper_latch_fingerprint.json`。

**harness 是后端无关的**（刻意如此）：它只跑引擎、只比对冻结数字。
P2 引入后端开关后，**同一个二进制**分别跑 legacy 档与 rust 档、比对**同一份**指纹
⇒ 双载 A/B 不需要改任何测试代码。这也让 P2 的开关只能是"后端选择"，不能是"测试分支"。

**必须合成 ROM —— 现有 fixture 没有牙**：仓库里的
`tests/fixtures/mapper_{uxrom,cnrom,axrom,cprom}.nes` 是 16 KiB 的 **NOP 雪橇**
（实测：头部 `4E 45 53 1A 01 00 20 00`，PRG 全 `0xEA`），**从不写 latch**。
用它做的指纹只能覆盖 power-on 映射，对写路径、bus conflict、iNES2 分支**全都没有牙**
⇒ 本批 14 个用例**各自合成 ROM**：内含一段真程序，向 `$8000` 写 `0x00..0x1F`
再写一次 `0xA5`。合成头**按 NES 2.0 规范写**（byte 9 = PRG-ROM 高位尺寸、
byte 10 = PRG-(NV)RAM、byte 11 = CHR-(NV)RAM），依据见 §8.6。

**四个布局**（`layout_info()`）：

| 板 | PRG | CHR | 程序位置 | 为什么 |
|---|---|---|---|---|
| UNROM | 4×16K | CHR-RAM | 最后一个 16K  bank's 偏移 0（`$C000` 固定） | `setprg16(0xc000, ~0)` 使 `$C000-$FFFF` 固定 |
| CNROM | 2×16K（32K 整体固定） | 4×8K CHR-ROM | PRG 偏移 `0x4000`（`$C000`） | `setprg32(0x8000, 0)` |
| ANROM | 4×16K = 2×32K | CHR-RAM | **两个 32K bank 的同一偏移 `0x4000`/`0xC000`** | `setprg32(0x8000, latche&0xF)` 切**整个** `$8000-$FFFF` ⇒ 程序必须在每个 bank 里复制一份，否则一次 latch 写就把正在运行的代码换掉 |
| CPROM | 2×16K（32K 整体固定） | 4×8K CHR-ROM | PRG 偏移 `0x4000`（`$C000`） | `setprg32(0x8000, 0)` |

**填充图案的作用**：每个 16K PRG bank 填**不同**的字节
（`0x03 / 0x0C / 0x30 / 0xC0`），每个 4K CHR slot 填 `0x40 + slot`。
前者是 bus conflict 的**抓手** —— 开了冲突后 `latche = V & CartBR($8000)`，
被 AND 进去的就是当前映射 bank 的填充字节 ⇒ 冲突链与不冲突链**必然不同**，
所以"冲突开/关"这一条变异腿能真的变红。后者让 `setchr8`（8K 粒度）与
`setchr4`（4K 粒度）都能选出**可观测**的不同内容。

**12 个用例矩阵**（r3 起为 **14 个**，见下表）：

| id | 板 | 头 | 覆盖点 |
|---|---|---|---|
| U1 | UNROM | iNES1.0 | 基线 |
| U2 | UNROM | iNES2 + PRG-RAM | §1.5 iNES2 强制 WRAM |
| U3 | UNROM | iNES2 submapper=2 | **bus conflict** |
| C1 | CNROM | iNES1.0 | 基线（含 `setprg8r(0x10,…)`） |
| C2 | CNROM | iNES1.0 | `RAMInitOption=1` ⇒ 0xFF 填充 |
| C3 | CNROM | iNES2 | §1.4 iNES2 分支（**无 "WRAM" 标签**） |
| C4 | CNROM | iNES2 submapper=2 | bus conflict + iNES2 分支 |
| **C5** | CNROM | iNES1.0 + **电池位** | §1.4 的**非 iNES2 电池分支**（`if (info->battery)`） |
| **C6** | CNROM | iNES2 + **PRG-NVRAM** | §1.4 的**iNES2 电池分支**（`if (info->battery_wram_size)`） |
| A1 | ANROM | iNES1.0 | 基线（含镜像位） |
| A2 | ANROM | iNES1.0 | `RAMInitOption=1` |
| A3 | ANROM | iNES2 | iNES2 分支 |
| A4 | ANROM | iNES1.0 | `RAMInitOption=3` ⇒ xoroshiro128+ 填充 |
| P1 | CPROM | iNES1.0 | 基线（chr4 对） |

**电池探针（r3 补）**：C5 / C6 额外探**电池缓冲登记进了哪个容器**：
`currCartInfo->SaveGame.size()` 与 `g_cart->save_games().size()`。
实测 legacy 两例都是 **1 / 0** ⇒ 电池缓冲**只落 `CartInfo::SaveGame`**，
**不**落 `Cart::save_games_` ⇒ 这正是"legacy 在 **init 期**登记"的形状
（`cart_obj` 此刻还是 null）。Rust 移植若把 `addSaveGameBuf` 挪到 power 期，
就会变成 **1 / 1**（双写）⇒ 两个计数同时变红。**这条探针直接锁住 §1.4 的登记相位。**


**探针（r3 起 9 项，全部读"CPU 看到的东西"，不读后端内部）**：
逐帧缓冲哈希 / 末帧哈希 / **PRG 窗口（power 时 + 终态）** /
**CHR 窗口（CPU 侧）** / **CHR 窗口（PPU 侧，走 `$2006`/`$2007`）** /
**WRAM 窗口（仅有 WRAM 的用例）** /
**17 字节状态体（哈希 + 长度）** / **存档（`FCEUSS_SaveMS` 哈希 + 长度）** /
**PPU 可见的 `vnapage[]` 镜像布局（power 时 + 终态）** /
**电池登记容器计数（`CartInfo::SaveGame` + `Cart::save_games_`）**。

⚠️ **存档哈希要屏蔽 ROM 路径**：ROM 落在系统临时目录里，路径一旦被写进存档，
指纹就会变成"本机专属"。故哈希前把路径与文件名从存档字节里抹成 0。

⚠️ **矫正表碰撞风险（已核）**：`ROM_CORRECTIONS`（`src/rust/crates/fceux11-formats/src/ines/ines_data.rs:1055-2446`，
共 278 条）里**确实有** mapper 2（13 条）、3（9 条）、7（1 条）、13（1 条）的条目。
CRC 的口径是 **PRG(补 `0xFF` 到 2 的幂) + CHR(同样补齐)**（`ines.rs:762-784`）。
⇒ 测试在装载后**断言 `gi->mappernum` 等于期望值**（碰撞会让装载后的 mapper 号对不上），
并把 PPU 可见的镜像布局一并记进指纹（碰撞改了镜像也会在指纹里显形）。

---

## 二、架构裁决（顾问审校 + 三个候选方案）

### 2.1 顾问审校结论（2026-12-08）

顾问对"一份共享 latch 内核 + 四条 sync 变体表"这一初版倾向提出的核心质疑是：
**共享内核 = 一个耦合模块，等于把 legacy 的全局共享静态量换个语言重演一遍**。

经 §1.2 实测，这个质疑**部分成立、部分不成立**：

- **成立的部分**：legacy 的耦合是**状态耦合**（30 个板共用一份可变 `latche`/WRAM），
  这份耦合必须消灭。
- **不成立的部分**：Rust 侧若只是**共享算法**（纯函数 + 每实例私有状态），
  则与 legacy 的**状态耦合**性质完全不同。

⇒ 裁决的关键判据不是"共享不共享代码"，而是 **"共享的是代码还是状态"**。

### 2.2 三个候选方案

| | **A · 共享内核 + 变体表** | **B · 四份完全独立状态机** | **C · 共享核心 + 四个独立板模块** |
|---|---|---|---|
| Rust 结构 | 1 个模块，内含 1 个核心 + 1 张 4 行表 | 4 个模块，各写一遍 latch/conflict/状态体/WRAM | 1 个 `latch` 核心（纯算法、**无全局状态**）+ **4 个独立板模块**（`uxrom.rs`/`cnrom.rs`/`axrom.rs`/`cprom.rs`），各带自己的 profile 与单测 |
| 板间状态耦合 | 无 | 无 | 无 |
| 板间**代码**复用 | 高（表驱动） | **零**（4 份重复） | 高（只复用真正相同的部分） |
| 重复风险 | 低 | **高**：`Latch_Init` 的 WRAM/handler/标签分叉（§1.4）四份各写一遍 ⇒ 板间语义漂移 | 低（分叉只在核心里写一次） |
| 每板可独立读、独立测、独立拆 | 弱（一个文件） | 强 | **强**（一个板 = 一个文件 + 一组单测） |
| 样板量 | 最小 | **最大**（4× FFI + 4× 状态体 + 4× WRAM 逻辑） | 中（核心写一次 + 4 个薄板模块） |
| 与 legacy 的"同构" | 不同构（表驱动） | 同构（每板一份，和 legacy 每板一个 sync 函数同形） | 不同构但**板粒度同构** |

### 2.3 裁决：**方案 C**（推荐）

**理由**：

1. **它同时满足"清晰解耦"和"模块独立"** —— 而 A 只满足前者，B 只满足后者。
   用户的倾向正是这一条，所以方案 C 不是折中，是**唯一同时满足两个约束的**。
2. **"共享"被严格限定在真正相同的那部分**：latch 字节、bus conflict 掩码、
   17 字节状态体骨架、WRAM 分配与 iNES2 规则 —— 这些在 legacy 里**本来就是同一份代码**
   （`Latch_Init`），Rust 侧共享它们是**消除重复**，不是**制造耦合**。
   板专属的部分（sync 动作表、状态体里 mirror 字节的取法、bus conflict 是否支持）
   **各自独立**。
3. **每板一个文件 + 一组单测** ⇒ 任何一个板将来单独再迁移/单独下线，都不动其它三个。
   这正是 A 做不到的。
4. **状态体骨架共享有实测依据**：四块板的 17 字节体**只有 3 个字节不同**
   （mapper 号、mirror 字节、wram 头字节），其余 14 字节全同 ⇒ 共享骨架
   + 板提供的 3 个字节，是**唯一不产生重复的写法**。
5. **B 的代价被低估**：B 要把 §1.4 那张"iNES2 分支有 `setprg8r` / 无 `WRAM` 标签"的
   分叉表复制四遍。四块板的差异是**行为**级别的，分叉写四遍 = 四倍漂移概率。

**已排除什么**：
- **排除 A**：表驱动把四块板压成四行数据，板的行为差异（ANROM 的镜像位、
  UNROM 的镜像字节推导、CPROM 的 chr4 对）藏在表的字段里，**读代码的人看不出板的行为**，
  与"清晰解耦"相反；且将来任何一块板要单独演进就得拆表。
- **排除 B**：四份重复的 latch/conflict/状态体/WRAM 逻辑，收益为零、漂移风险最大。

### 2.4 业主裁决（r2 已定；原为"待裁决"点选式问卷）

| 编号 | 问题 | 我的建议 |
|---|---|---|
| **Q1** | 架构选 A / B / C | **C**（§2.3） |
| **Q2** | 四块板**同批一次迁完**，还是**逐号推进**（2 → 3 → 7 → 13） | **同批**。四块板共用同一份核心与同一套门禁；逐号推进会让"共享核心"退化成"四轮重复建核心"，且 §1.4 的分叉在第一批就要处理完 |
| **Q3** | 过渡期后端开关形态：**全局一个开关**（四板同进同退）vs **按号开关表** | **全局一个**。开关只活两个阶段（P2 引入 / P4 删除），按号表是纯开销；A/B 双载比对可以整批跑 |

---

## 三、目标架构

### 3.1 依赖方向（单向）

```
Rust: latch/ uxrom.rs cnrom.rs axrom.rs cprom.rs   ──产出──▶  Plan (op 表)
                              │
C++  : src/mapper_latch_rust.cpp  ◀── 唯一 C ABI 调用点 ── 应用 Plan 到 Bus
```

Rust **不**回调 C++、**不**持函数指针、**不**碰读热路径。
C++ 是唯一写 Bus 的地方 ⇒ 掩码数学只有一份实现（沿用 mapper 0 的立规）。

### 3.2 Rust 侧模块结构

```
src/rust/crates/fceux11-mapper/src/
  lib.rs          (crate 根；ABI_REVISION；pub mod latch;)
  plan.rs         (现有，冻结 op 表 —— 本批【零改动】)
  state.rs        (现有 mapper 0 状态 —— 零改动)
  ffi.rs          (现有 mapper 0 ABI —— 零改动)
  nrom.rs         (现有 —— 零改动)
  latch/
    mod.rs        (LatchProfile / LatchSpec / Latch 核心：latche、bus conflict、
                   状态体骨架、WRAM 分配、iNES2 规则)
    uxrom.rs      (UNROM：profile + sync + 状态体三字节)
    cnrom.rs      (CNROM)
    axrom.rs      (ANROM)
    cprom.rs      (CPROM)
  ffi_latch.rs    (本族 C ABI)
```

⇒ **mapper 0 的五个文件零改动** ⇒ mapper 0 零回归。

Rust 侧**不做**的事：读总线（无 `CartBR` 等价物）、分配/填充 WRAM 之外的引擎对象、
调用 `FCEU_*` 任何函数。

### 3.3 C ABI（8 个符号，board 在 create 时确定）

```c
uint32_t fceux11_mapper_latch_probe(void);                       // ABI 版本

int32_t  fceux11_mapper_latch_create(const LatchSpec*, LatchInit*);
int32_t  fceux11_mapper_latch_begin (LatchCtx*, Plan*);          // init 期总线效果
int32_t  fceux11_mapper_latch_power (LatchCtx*, Plan*);          // LatchPower 期
int32_t  fceux11_mapper_latch_write (LatchCtx*, uint32 addr, uint8 val,
                                     uint8 bus_value, Plan*);    // LatchWrite
int32_t  fceux11_mapper_latch_resync(LatchCtx*, Plan*);          // StateRestore
uint32_t fceux11_mapper_latch_snapshot(LatchCtx*, uint8* dst, uint32 cap); // 17 字节
void     fceux11_mapper_latch_close (LatchCtx*);
```

`LatchSpec`（进）：

| 字段 | 来源 | 用途 |
|---|---|---|
| `board` | 2/3/7/13 | 选板模块 |
| `mirror_raw` | `Cart::mirror_raw()` | UNROM 状态体第 1 字节 |
| `wram_size_hdr` / `bat_wram_hdr` | `info->wram_size` / `battery_wram_size` | iNES2 规则 + UNROM 状态体 |
| `ines2` / `submapper` / `battery` | `info->*` | iNES2 规则 + bus conflict |

`LatchInit`（出）：

| 字段 | 含义 |
|---|---|
| `ctx` | 不透明上下文 |
| `wram` / `wram_len` | WRAM 基址与长度（无 WRAM 时为 0 / null） |
| `latche_ptr` | **live** latch 字节的稳定地址（C++ 用它注册 `AddExState("LATC")`） |
| `bus_conflict` | Rust 决定的冲突开关（C++ 只记住，不重算） |
| `wram_enabled` | 是否分配了 WRAM（供 C++ 决定是否 `SetupCartPRGMapping`） |
| `battery` | 是否电池存档 |

⚠️ **`latche_ptr` 必须是 live 缓冲**（§1.4），不是副本。

### 3.4 C++ 侧结构

`src/mapper_latch_rust.{h,cpp}` —— **唯一** `fceux11_mapper_latch_*` 调用点：

1. `apply_op()` —— 复用 mapper 0 的执行器形状，新增 `InstallWrite` 的 `aux=1` 分支
   （`aux=0` → `CartBW`，**保持 mapper 0 行为不变**）。
2. `RustLatchWrite(uint32 A, uint8 V)` —— 写处理器：
   ```
   uint8 busval = 0;
   if (g_bus_conflict) busval = CartBR(A);   // ① 旧映射下读
   fceux11_mapper_latch_write(ctx, A, V, busval, &plan);
   apply_plan(plan);                          // ② 应用新映射
   ```
3. 四个 Init trampoline（`UNROM_Init` / `CNROM_Init` / `ANROM_Init` / `CPROM_Init`）
   —— 符号名保留（loader 表 `ines_bmap.h` / `unif_bmap.h` **零改动**）。
4. 四个 Cart 子类 `RustUxromCart` / `RustCnromCart` / `RustAnromCart` / `RustCpromCart`
   —— 各自 `on_power` / `on_close` / `save_mapper_state`（17 字节，取自 Rust）。
5. 四个 `MapperEntryRegister` 的 factory 改为按后端开关选 legacy Cart 还是 Rust Cart。

`src/boards/datalatch.cpp` 的改动**限于**：

- 删除 `UNROMSync` / `CNROMSync` / `ANROMSync` / `CPROMSync`（P4）；
- 四个 `*_Init` 改为 trampoline（P2 起）；
- 四个 legacy Cart 子类的 `save_mapper_state()` 改为读 Rust（P2 起，legacy 档仍走 legacy 读法）；
- **导出**一个小函数给 Rust 路径释放 legacy `WRAM_owner`（见 §六 R7）；
- **其余 26 个板与全部共享静态量：零改动**。

### 3.5 状态与存档映射（逐字复刻）

| legacy 行为 | Rust 路径 |
|---|---|
| `AddExState(&latche,1,0,"LATC")` | `AddExState(init.latche_ptr, 1, 0, "LATC")` —— **live 指针** |
| 非 iNES2：`AddExState(WRAM,8192,0,"WRAM")` | 同（Rust 分配的 WRAM 基址） |
| iNES2：**无** "WRAM" 标签 | 同（**不注册**） |
| `addSaveGameBuf(WRAM, 8192)`：非 iNES2 判 `battery`；iNES2 判 `battery_wram_size` | 同（判据不同，逐字复刻） |
| `FCEU_CheatAddRAM(WRAMSIZE>>10, 0x6000, WRAM)` | power 期 op 13（执行器用 C++ 侧 WRAM 指针） |
| `GameStateRestore = StateRestore` → `WSync()` | `GameStateRestore = RustLatchStateRestore` → `resync`（**不复位 latche**） |
| 17 字节状态体 | Rust `snapshot()` 产出，C++ 原样返回 |

### 3.6 后端开关的生灭周期（**回答业主"为什么不能像 mapper 0 那样直接删掉"**）

| 阶段 | 开关状态 |
|---|---|
| P0/P1 | 不存在（Rust 还没接引擎） |
| **P2** | **引入**：`SDL.MapperBackend` 等价项 + `FCEUX11_MAPPER_BACKEND` 环境变量，默认 `legacy` |
| P3 | 存在，双载 A/B 用 |
| **P4** | **随 legacy 一起删**（终态与 mapper 0 一致：**无开关**） |
| P5 | 无 |

⇒ 开关是**迁移期脚手架**，不是长期形态。mapper 0 之所以"能直接删"，
是因为它**没有并存期**（P1 写完 Rust，P2 一次性接管，legacy 直接删）；
本族因为要**双载 A/B 验收**，必须先并存 ⇒ 必须有开关 ⇒ 但它**只活两个阶段**。

---

## 四、阶段编排

### P0 · 基线冻结（不写业务）

**目标**：把"legacy 的真实行为"冻成不可篡改的指纹，**在动任何代码之前**。

1. 写 `tests/f11qa/boards/mapper_latch_golden_test.cpp`：
   - 复用 `mapper0_golden_test.cpp` 的范式（无头、逐 ROM 独立 `Kill()`+`Initialize()`、
     显式 `xoroshiro128plus_seed(RAMInitSeed)`、`disableBatteryLoading=1`、
     输入置 `SI_NONE`、关状态录制器、`FCEUI_Sound(44100)`）。
   - 四板各一份捕获，逐项记录：
     **逐帧缓冲哈希**（60 帧）、**末帧哈希**、**PRG 窗口**（`$8000`/`$C000` 各若干字节）、
     **CHR 窗口**、**镜像模式**（power 后 / 一次 latch 写后）、**WRAM 内容哈希**、
     **17 字节状态体**、**存档哈希**。
   - **iNES2 变体**：现场合成 iNES2 头（`mapper210_mirror_test` 手法），覆盖
     ① iNES2 + UNROM + PRG-RAM 声明（验 §1.5 强制 WRAM）、
     ② iNES2 + UNROM submapper=2（验 **bus conflict**）、
     ③ iNES2 + CNROM submapper=2。
2. 落 `tests/fixtures/golden_mapper_latch_fingerprint.json`（**从 legacy 捕获**）。
3. 门禁登记进 `tests/CMakeLists.txt`（`fceux11_add_test_executable`）。
4. **此阶段的门禁只跑 legacy**（Rust 还不存在）—— 目的是把基线钉死。

**出口**：冻结指纹文件生成且 `mapper_latch_golden_test` 在 legacy 下全绿；
此后**任何漂移都算回归**。

**门禁**：`ctest -LE perf` 不回归；`cargo test --all-targets -p fceux11-mapper` 仍全绿。

#### P0 实测读数（r2，2026-12-08）

| 项 | 读数 |
|---|---|
| 新门禁 | `tests/f11qa/boards/mapper_latch_golden_test.cpp` + ctest 项 `mapper_latch_golden_test` |
| 指纹 | `tests/fixtures/golden_mapper_latch_fingerprint.json`（**14 个用例**，r3 补了两个电池用例） |
| 断言数 | **207 / 207 全绿**（r2 的 12 用例为 153 断言；r3 加 2 用例 + 电池探针） |
| **可重复性** | **两次捕获逐字节一致**（SHA256 相同）⇒ PPU 侧 CHR 探针稳定 |
| 14 个用例 | U1/U2/U3（UNROM）· C1/C2/C3/C4/**C5/C6**（CNROM，含两条电池分支）· A1/A2/A3/A4（ANROM）· P1（CPROM） |

> ⚠️ **上表是 P0 当时的历史读数（14 用例 / 207 断言）**。r10 补了存档往返探针与 U4 用例后，
> **当前基线是 15 用例 / 236 断言**（`tests/fixtures/golden_mapper_latch_fingerprint.json`）。
> 引用"P0 读数"时须写明是哪一份基线。

**P0 期间实测钉死的四件事**（都是后续 Rust 实现的直接依据）：

1. **bus conflict 确实生效且可观测**：U3（UNROM + NES2 submapper 2）的状态体
   latche 字节 = **`0xA0`**、C4（CNROM + NES2 submapper 2）= **`0x01`**，
   两者都是 `0xA5 & CartBR($8000)` 的结果 ⇒ 冲突链与不冲突链（`0xA5`）**必然不同**
   ⇒ 变异腿 M1 有牙。
2. **§1.4 的存档标签分叉直接体现在存档长度上**：iNES 1.0 的 CNROM/ANROM 存档
   **79345 / 87545** 字节（含 "WRAM" 块），iNES 2.0 的同名板 **71145 / 71281**
   字节（不含）⇒ 差值 ≈ 8192 + 8 ⇒ Rust 路径若少注册/多注册 "WRAM" 标签，
   存档长度立刻对不上。
3. **§1.5 的 iNES2 强制 WRAM 生效**：U2（NES2 + 声明 PRG-RAM）的 WRAM 窗口
   有内容（哈希 ≠ 0），而 U3（NES2 + 不声明）没有 ⇒ 强制规则生效。
   同时 U2 的状态体第 2 字节 = **`0x80`**（= 头字段 `wram_size` 128 的低字节），
   U1/U3 = `0x00` ⇒ §1.3 那个"状态体装的是**头字段**而不是实际分配值"的怪癖
   **可观测**。
4. **CHR 探针必须走 PPU，不能走 CPU 读窗口**：`ARead[$0000-$1FFF]` 是 **CPU 侧**
   窗口，与 `setchr8`/`setchr4` 改写的 `VPageR`（PPU 侧）**毫无关系** ——
   第一版探针读 `ARead` 时，CNROM/CPROM 的 CHR 切换**完全测不出来**
   （"neither PRG nor CHR changed"）。改走 `$2006`/`$2007` 后，
   CNROM（`setchr8`）与 CPROM（`setchr4`）的 CHR 哈希**互不相同**且各自稳定。
   ⚠️ 该探针**会移动 PPU 的 VRAM 地址**，故它**排在存档捕获之后**执行。

**P0 期间修掉的三个自身缺陷**（都是新写的测试自己犯的）：
① 向量偏移写成 `0xFFFC`（RESET）导致 `+6` 越界 ⇒ ROM 构建被判失败（应为 NMI 位 `0xFFFA`）；
② U2 装载失败后 `caps` 与 `kCases` 索引错位 ⇒ 打印的行标签**整体偏移一位**（改为按 id 配对）；
③ `AWrite` 不存在（正确名字是 `BWrite`）。

#### P0 的"门禁有牙"验证（两条变异腿，2026-12-08 实测）

P0 的全部价值在于"legacy 删掉后它是唯一的 parity 锚"。若它对 legacy 自己的改动都不敏感，
P1 之后所有 Rust 实现都会"照着一张没有牙齿的表"自证通过。⇒ **在写任何 Rust 之前**
先拿 legacy 自己开刀，两条腿都实测变红并已还原（`git diff src/boards/datalatch.cpp` 为空）：

| 腿 | 变异（legacy 一行） | 实测读数（14 用例指纹） | 变红点 |
|---|---|---|---|
| **V1** | `datalatch.cpp:40` `latche = V & CartBR(A)` → `latche = V`（关掉 bus conflict） | **202 passed / 5 failed** | U3：PRG 窗口 + 状态体 + 存档哈希；C4：状态体 + 存档哈希 |
| **V2** | `Latch_Init` 的 iNES2 分支补 `AddExState(WRAM, WRAMSIZE, 0, "WRAM")` | **197 passed / 10 failed** | 5 个走 iNES2 分支且有 WRAM 的用例（U2 / C3 / C4 / C6 / A3）的**存档长度**（71145/71281 → 79345/79481，差 8200 = 8192 + 8）与存档哈希 |

⇒ 结论：**bus conflict 与 "WRAM" 存档标签分叉这两条最易错的行为，都被这张指纹咬住了**。
这两条也正是 P1 的 Rust 实现最容易写错的地方（Rust 侧要自己复刻 §1.4 的分叉，
并自己算 `V & bus_value`），⇒ 门禁有效，P0 可以收口。

⚠️ **这两条腿只验了 legacy 自身**；**r3 补的电池相位探针（C5/C6 的 `batt=1/0`）
尚未配变异腿** ⇒ P3 要补第三条：

| 腿 | 变异 | **预期读数（r4 写死，P3 直接照此验收）** | 变红点 |
|---|---|---|---|
| **V3** | 把 `addSaveGameBuf` 从 `Latch_Init`（init 相位）挪到 `LatchPower`（power 相位） | **基线 207/207 → 少 2 项** ⇒ **205 passed / 2 failed** | C5 与 C6 的 `battery (Cart)` 探针：`1/0` → **`1/1`**（`Cart::save_games_` 也收到一条 ⇒ 双写） |

⇒ 判据：**只允许恰好 2 项红，且红点必须正是 C5/C6 的 `battery (Cart)`**。
若红点落在别处 ⇒ 变异引入的是别的问题（不是本腿要验的那一维），**要停下来查，
不要把它当成"本腿已闭合"**。

⚠️ **V3 只改 legacy 时，"电池缓冲登记在哪个相位"这一维是**正反都有**的；
但 **Rust 路径**上它只有**正向读数**（Rust 必须自己选相位）⇒
**P3 的 Rust 侧验收必须额外断言 `battery (Cart)` 仍是 0**，
否则一个把 `addSaveGameBuf` 写进 power 的 Rust 实现会静默双写而不被察觉。

### P1 · Rust 核心 + 四板模块 + 纯单测（不接引擎）

> ⚠️ **本节的具体设计（r4 记录）未经顾问评审**：顾问在该节点连续三次返回
> "no advice"（`advisor` 工具空返回），故以下是**我自己的记录与推理**，
> 不是顾问的裁决。**P1 开工前若顾问恢复可用，应回头评审本节。**

**设计要点（r4 定稿）**

1. **`latch/mod.rs` = 共享核心**（纯算法、**无全局状态**）：
   - `LatchSpec`（进）/ `LatchProfile`（板描述）/ `Latch`（**每实例私有**的
     `latche` / `latche_init` / `bus_conflict` / WRAM `Vec`）。
   - `new()`：复刻 iNES2 强制 WRAM 规则（§1.5）与 iNES2/非 iNES2 的
     **WRAM 分配分叉**（§1.4）——**两条分叉都在核心里写一次**，四板共用。
   - `begin(plan)`：iNES2 init 期总线效果（§1.4 表末列，**仅 iNES2 有**）。
   - `power(plan)`：`latche = latche_init` → 调本板 `sync` → handler 安装 → cheat RAM（§1.7）。
   - `write(addr, val, bus_value, plan)`：`bus_conflict ? (val & bus_value) : val` → `sync`。
   - `resync(plan)`：用**当前** `latche` 重放 `sync`（**不复位**）。
   - `snapshot(dst)`：17 字节体（骨架在核心，三字节由板提供）。
2. **四个板模块各一份**（`latch/uxrom.rs` / `cnrom.rs` / `axrom.rs` / `cprom.rs`）：
   各自提供 `profile`（mapper 号 / 状态体三字节 / wram 默认值 / bus conflict 能力 /
   写窗口）与 `sync(latche, plan)`。**四块板的 sync 序列结构上互不相同**
   （UNROM/CNROM/ANROM/CPROM 各是三句不同的 op），所以**不做表驱动**——
   表驱动会把板的行为差异藏进字段里，与 §2.3 的裁决相反。
3. **`ffi_latch.rs` = 8 个符号**（board 在 create 时确定）：
   `probe` / `create` / `begin` / `power` / `write` / `resync` / `snapshot` / `close`，
   全部 `#[unsafe(no_mangle)]` + 指针自检 + 错误码返回
   （`panic = "abort"`，跨界 panic 会带走整个模拟器）。
   **ABI 只有一份**（运行时按 board 分派）⇒ 不做 4×8=32 个符号的样板。
4. **WRAM 归属**：Rust 侧拥有分配（沿用 mapper 0 的先例），
   C++ 侧在 **init 相位**做引擎登记（`SetupCartPRGMapping` / `addSaveGameBuf` /
   `AddExState("WRAM")` / `AddExState("LATC")`）。
   ⚠️ **登记必须在 init 相位**：`addSaveGameBuf` 在 `cart_obj` 还是 null 时
   只落 `CartInfo::SaveGame`；挪到 power 相位会变成**双写**
   ⇒ 冻结指纹的电池探针从 **1/0** 变 **1/1** ⇒ 直接被抓（§四 P3 的第三条变异腿）。
5. **单测**（Rust 侧，不接引擎）：
   - 每板：`sync` 产出的 op 序列逐条比对（kind + a + b + aux）+ `plan.len` 恒定；
   - bus conflict：`val & bus_value` 真值表（含 `bus_value = 0x00` / `0xFF`）；
   - 非冲突路径：`bus_value` 被忽略；
   - 状态体：三字节差异 + 其余 14 字节全零 + 长度恒 17；
   - iNES2 规则：`(wram_size + bat_wram_size) > 0` ⇒ WRAM 开，否则按板默认
     （**核心只断言 `wram_enabled`**；"哪个分支注册 WRAM 标签"是 **C++ 侧**规则，见 r6）；
   - `power` 复位 `latche`，`resync` 不复位（**两条腿都要**）。

**出口（r4 精确化，r5 按实际改动修正）**：

| 判据 | 命令 / 读数 | r5 实测 |
|---|---|---|
| **C++ 侧一行未动** | `git diff --stat -- 'src/' ':!src/rust'` **为空**（Rust crate 就在 `src/rust/` 下，故要排除它；本 pathspec 已实测） | ✅ **空** |
| **mapper 0 三个文件零改动** | `git diff --stat -- .../nrom.rs .../state.rs .../ffi.rs` **为空** | ✅ **空** |
| **`plan.rs` 只增不改** | 只允许**新增** `HANDLER_LATCH_WRITE = 1`（既有 13 个 op kind 的编号与语义一字不动；`HANDLER_CART_BR`/`HANDLER_CART_BW` 仍为 0） | ✅ **+11 行（1 常量 + 注释）** |
| **`lib.rs` 只增声明** | 只允许新增 2 行 `pub mod` + 模块图条目 | ✅ **+5 行** |
| Rust 单测全绿 | `cargo test --all-targets -p fceux11-mapper` | ✅ **109/0**（原 43 + 新 66） |
| 全量门禁不回归 | `ctest --test-dir build -LE perf` **58/58**；CI 同款 `cargo test --all-targets -p gba-core -p … -p fceux11-mapper` | 见 §五 |

> ⚠️ **r4 写的"`plan.rs` / `lib.rs` 零改动"在 r5 被自己推翻**：它们**必须**动
> （前者要加第三个 handler id，否则 latch 写处理器没有编号可用；
> 后者要声明两个新模块）。**修正为"只增不改"**，并已按上表实测。
> 这是本批第二次出现"计划写得比现实乐观"⇒ **P2 起，出口判据一律先写"允许的改动范围"，
> 再写"必须为空的检查"**，不要写"零改动"这种绝对句。

### P2 · C++ 执行器 + trampoline + 临时后端开关（默认 legacy）

> ⚠️ **本节未经顾问专项评审**：顾问连续两轮返回的是同一份"未决项清单"，
> 没有给出 P2 的设计评审（它自己也要求"若返回为空，就在动手前把决策写下来并标注未评审"）。
> ⇒ 以下是**我的决策与推理**，开工前应回头请顾问评审。

**决策（r7 记录）**

| 决策点 | 结论 | 理由 |
|---|---|---|
| **开关机制** | **只用一个环境变量** `FCEUX11_MAPPER_BACKEND=rust`（默认 `legacy`）。**不加配置项** | 开关只活 P2→P4 两个阶段；配置项要动 `Config`/i18n/菜单 ⇒ 三倍churn 换一个临时态。**环境变量还能被 ctest 直接注入** ⇒ P3 的双载 A/B 天然可自动化 |
| **开关的粒度** | **全局一个**（四块板同进同退），**不带按号表** | Q3 已裁决；按号表是纯开销 |
| **C++ 文件** | 新增 `src/mapper_latch_rust.{h,cpp}`（与 `src/mapper0_rust.{h,cpp}` 同形） | 一个文件 = 唯一 C ABI 调用点（守卫 G2） |
| **四个 Init trampoline** | `UNROM_Init` / `CNROM_Init` / `ANROM_Init` / `CPROM_Init` **留在 `datalatch.cpp`**（符号名与 loader 表不动），内部按开关分派：legacy 档调原 `Latch_Init`，rust 档调新 trampoline | loader 表 `ines_bmap.h` / `unif_bmap.h` **零改动** ⇒ UNIF 也自动覆盖（R16） |
| **四个 Rust Cart 子类** | 新增 `RustUxromCart` / `RustCnromCart` / `RustAnromCart` / `RustCpromCart`（`MapperStrategyA` 的子类），`save_mapper_state()` 取 Rust 快照；**legacy 的四个 Cart 子类保留**（P2 期间 legacy 档还要用） | P4 才删 legacy 的四个 Cart 子类 |
| **后端选择点** | 在**四个 `MapperEntryRegister` 的 factory** 里按开关选 Cart 子类 | factory 是"这块板用哪个 Cart"的唯一决策点 ⇒ 开关只影响这四块板 |
| **`GameStateRestore`** | rust 档下设成**自己的** restore 函数（重放 Rust 的 `resync`）；**legacy 档完全不动**（那 26 块板照旧用 `Latch_Init` 设的 `StateRestore`） | `GameStateRestore` 是**全局单槽**，但一次只装一块卡 ⇒ 两个后端各自设自己的，互不干扰 |
| **电池分支的判据** | **非 iNES2 档**用 `info->battery`（头字节 6 bit 1）；**iNES2 档**用 `info->battery_wram_size`（头字节 10 高半字节）—— **两者判的不是同一个字段** | legacy `datalatch.cpp:122-124` 与 `:111-114` 用的就是不同字段 ⇒ iNES2 的 trampoline **不得**用 `LatchInit.battery`（那是头的电池位） |
| **"WRAM" 存档标签** | 非 iNES2 档注册 `AddExState(WRAM, 8192, 0, "WRAM")`；**iNES2 档不注册** | legacy 的不对称分叉（§1.4）—— **这是 C++ 侧规则**，Rust 核心只给 `wram_enabled`（r6 纠正） |
| **handler id** | 执行器里用**字面量 1** + 注释指回 `plan.rs`（生成头拿不到该常量，见 R18）；Rust 侧有 `HANDLER_LATCH_WRITE == 1` 的断言兜底 | cbindgen 的 `#define` 会被 `extract_body` 丢掉 |
| **WRAM 释放** | Rust Init 释放上一个 Rust ctx；**并释放 legacy 的 `WRAM_owner`**（复刻 legacy"每次 latch 装载都释放上一块 WRAM"） | legacy 的 `Latch_Init` 每次都 `WRAM_owner = FCEU_gmalloc_unique(...)`（赋值即释放旧的） |

**出口（r4 立的规矩：先写"允许的改动范围"）**

| 判据 | 允许的改动范围 | 必须为空的检查 |
|---|---|---|
| `src/boards/datalatch.cpp` | **允许**：四个 `*_Init` 变 trampoline、四个 legacy sync 删除（P4）、导出"释放 legacy WRAM"的小函数 | `grep -c "Latch_Init(" src/boards/datalatch.cpp` == **26**（P4 后） |
| `src/boards/datalatch_carts.h` | **允许**：新增四个 Rust Cart 子类的声明 | 四个 legacy Cart 子类的声明**仍在**（P4 才删） |
| `src/mapper_latch_rust.{h,cpp}` | 新增 | `grep -rn "fceux11_mapper_latch_" src/` 只命中**这一个** .cpp（守卫 G2） |
| `src/rust/crates/fceux11-mapper/` | **只读**：P1 已定稿，P2 不应再改 Rust（若必须改，先说明理由） | `git diff --stat -- src/rust` == 空 |
| 开关 | 新增环境变量读取 | P4 时 `grep -rn "MAPPER_BACKEND" src/` 为空（守卫 G8） |

**行为出口**：`FCEUX11_MAPPER_BACKEND=legacy` 与 `=rust` **都能跑**（rust 档此时尚未验收通过，
只要求不崩、不回归）；**默认档（legacy）行为与 P0 完全一致** ⇒ 由
`mapper_latch_golden_test` 在 legacy 档下**仍是 207/207**来证明。

**P2 实测读数（r9，2026-12-08）**

| 判据 | 读数 |
|---|---|
| `mapper_latch_golden_test`（**legacy 档**，默认） | **207/207 全绿** ⇒ 不回归 |
| `mapper_latch_golden_test`（**rust 档**，`FCEUX11_MAPPER_BACKEND=rust`） | **207/207 全绿** ⇒ **Rust 路径与 legacy 在同一份冻结指纹上逐字节一致** |
| 覆盖到的行为维度 | 逐帧缓冲哈希（60 帧）· PRG 窗口（power+终态）· CHR 窗口（CPU 侧 + PPU 侧）· `$6000` 窗口 · **17 字节状态体** · **存档（哈希+长度）** · **电池登记容器计数** · 镜像布局 —— 含 bus conflict（U3/C4）、iNES 2.0 两条分支（U2/C3/C4/A3）、两条电池分支（C5/C6）、三档 `RAMInitOption`（C2/A2/A4） |
| Rust 门禁 | 全部 crate **0 failed**（mapper crate 109/0） |
| 编译错误（自查修掉的） | `RustLatchWrite` 在 `apply_op` 之后才定义 ⇒ 加前置声明 |

> ⚠️ **上表的 207/207 也是 14 用例旧基线的历史读数**；r10 起两档的现基线读数是
> **236 / 0**（legacy 档与 rust 档均如此，2026-12-11 复核）。

⇒ **P3 的核心验收（双载 A/B 逐字节一致）提前达成**。
⇒ 但 **P3 仍未完成**：还差 ① 6 条变异腿（M1–M6）证明**Rust 侧**的每条能力都有牙
（现在只是"两档相同"，还没证明"两档同时错"会被抓到）；② R16 的 **UNIF 用例**（Rust 路径
天然覆盖 UNIF，但指纹是纯 iNES）。

### P3 · 双载 A/B 验收（**本批的核心验收**）

1. `mapper_latch_golden_test` 增加**双档**运行：同一份指纹，legacy 档与 rust 档
   **逐项**比对（逐帧缓冲 / PRG 窗口 / CHR 窗口 / 镜像 / WRAM / 17 字节体 / 存档哈希）。
2. 覆盖矩阵：

   | 用例 | 板 | 头 | 关键点 |
   |---|---|---|---|
   | U1 | UNROM | iNES1.0 | 基线 |
   | U2 | UNROM | iNES2 + PRG-RAM | §1.5 强制 WRAM（且状态体第 2 字节 = `0x80`） |
   | U3 | UNROM | iNES2 submapper=2 | **bus conflict**（latche = `0xA0`） |
   | **U4** | UNROM | iNES1.0 + **垂直镜像** | 状态体 mirror 字节的**输入**分支（`mirror_raw == 1`）；**输出恒 `0x00`**（legacy 死代码，见 R20） |
   | C1 | CNROM | iNES1.0 | 基线（含 `setprg8r(0x10,…)`） |
   | C2 | CNROM | iNES1.0 | `RAMInitOption=1` |
   | C3 | CNROM | iNES2 | §1.4 iNES2 分支（**无 "WRAM" 标签**） |
   | C4 | CNROM | iNES2 submapper=2 | bus conflict（latche = `0x01`）+ iNES2 分支 |
   | **C5** | CNROM | iNES1.0 + 电池位 | §1.4 的**非 iNES2 电池分支** |
   | **C6** | CNROM | iNES2 + PRG-NVRAM | §1.4 的**iNES2 电池分支** |
   | A1 | ANROM | iNES1.0 | 基线（镜像位随 `latche>>4` 变） |
   | A2 | ANROM | iNES1.0 | `RAMInitOption=1` |
   | A3 | ANROM | iNES2 | iNES2 分支 |
   | A4 | ANROM | iNES1.0 | `RAMInitOption=3`（xoroshiro128+） |
   | P1 | CPROM | iNES1.0 | chr4 对 |

   ⇒ 实际指纹是 **15 个用例**（r10 起；r1 写的 8 个、r2 写的 12 个都不准），
   与 `tests/fixtures/golden_mapper_latch_fingerprint.json` 一致。

   **⇒ r10 补了两处覆盖缺口（否则下面的变异腿是空的）**：

   | 缺口 | 为什么是空的 | 补法 |
   |---|---|---|
   | **读档路径从未被测** | 原指纹只 `FCEUSS_SaveMS` **存**、从不**读** ⇒ 一条"读档后行为错了"的变异**一条都红不了** | 加**存档往返探针**：存 → 载回来 → 重测（PRG 窗口 + 状态体 + 镜像），哈希入基线 |
   | **状态体 mirror 字节的"输入"分支从未被测** | 原 14 个用例的 header mirror 位**全是 0** ⇒ UNROM 那个字节本来就是 `0x00` ⇒ 改成任何常量都**什么都不会变** | 加 **U4 用例**（UNROM + **垂直**镜像）⇒ 覆盖 `mirror_raw == 1` 的**输入**分支（⚠️ **输出恒 `0x00`**：legacy 的推导是死代码，见 R20 —— r2/r10 写的"覆盖 `0x01` 分支"是**错的措辞**，r12 已更正） |

   ⇒ 基线重捕获：**14 → 15 用例、207 → 236 断言**；**逐值比对证明既有 14 个用例的
   14 个字段差异数 = 0**（新增探针没扰动任何既有测量），两次捕获逐字节一致。

3. **变异腿**（每条都要能真的把门禁变红，退出码非 0）：

   **r10 实测的三条 Rust-only 腿**（**只改 Rust、不动 legacy** ⇒ 证明的是
   "冻结指纹能抓到 **Rust 侧**的错误"，这与 P0 的 V1/V2/V3 证明"能抓到 legacy 侧"是两件事）：

   | 腿 | 变异 | 读数（rust 档） | 红点 |
   |---|---|---|---|
   | **M1** | `latch/mod.rs` 的 `write()` 关掉 bus conflict 掩码 | **229 / 7** | U3（PRG 窗口 + 状态体 + 存档哈希 + 往返）+ C4（状态体 + 存档哈希 + 往返）⇒ **恰好是 bus conflict 的两个用例** |
   | **M2** | `resync()` 改成按 bank 0 重放映射（等价于"power 复位 latche 后再重放"） | **222 / 14** | **全部落在"读档后状态"这一维**：存档往返探针 + CNROM 的 CHR 窗口（bank 0 ⇒ CHR 窗口变了）⇒ ⚠️ **在旧基线上这条腿一条都红不了** |
   | **M4** | `uxrom.rs` 的状态体 mirror 字节改成按 header 推导 | **234 / 2** | **恰好是 U4**（状态体哈希 + 往返探针）⇒ **这条腿记录的就是我自己在 P2 引入的那个缺陷**（R20） |

   ⇒ **M1/M2/M4 三条腿全部闭合**（每条都能让门禁变红、退出码非 0、还原后全绿）。
   ⇒ **M4 的价值最高**：它把"我按正确推导写、legacy 是死代码"这个分歧**固化成了门禁**
   ⇒ 以后谁再把那段推导"顺手修正"成按 header 推导，门禁会立刻抓住。

   > ⚠️ **流程教训（r10 实录）**：M4 的变异**还原漏了一次** ⇒ 差点把"按 header 推导"
   > 的变异版提交上去（远端未受影响，但工作区里多了一个 `MUTATION-M4` 标记，
   > 且当时**构建产物是错的**）。⇒ **变异腿流程加一条硬规则**：
   > **还原后必须重建 + 复验两档 + 确认无 `MUTATION-` 残留，才能提交**；
   > 提交前自检
   > `Select-String -Path src/rust/crates/fceux11-mapper/src/latch/*.rs -Pattern 'MUTATION-'`
   > 为空。

   > ⚠️ **流程教训二（r11，CI 抓出来的）**：**Rust 的 `#[cfg(test)]` 代码不在 C++
   > 目标的编译路径里** ⇒ 改完 Rust 源码后**只重建 C++ 目标，Rust 单测根本不会被
   > 编译到** ⇒ 我在本地把"改 `uxrom.rs`（复刻 legacy 死代码）"做完之后，
   > **只重建了 C++ 目标、没重跑 `cargo test`** ⇒ `latch/mod.rs` 里一条仍断言
   > `0x01` 的核心层单测**在本地从未被编译**。
   > ⇒ **CI F11QA #190 的 `cargo test` 步抓到了它**（108 passed / 1 failed），
   > 而同一轮里 **ctest 58/58、R4 gate、F11QA 矩阵（grade B / pass_to_fail=0）
   > 全绿** ⇒ 即"**CI 的 Rust 门禁比我的本地流程更严**"。
   > ⇒ **硬规则**：**改任何 Rust 源码 ⇒ 必须单独跑 `cargo test`（含全 workspace）**，
   > **不能只重建 C++ 目标**；C++ 目标重建 ≠ Rust 代码被编译。

   **r12 实测的四条腿**（**打的是"新实现"**：`src/mapper_latch_rust.cpp` 与
   `latch/mod.rs` ⇒ **P4 删掉 legacy 之后依然有效**，是 P4 的前置安全网）：

   | 腿 | 变异点 | 读数（rust 档） | 红点 |
   |---|---|---|---|
   | **M3** | `mapper_latch_rust.cpp:305` 的 `AddExState(g_wram,…,"WRAM")` 挪进 iNES2 分支 | **226 / 10** | **恰好是 5 个 iNES2+WRAM 用例**（U2 / C3 / C4 / C6 / A3）的 savestate 长度 + 哈希，每例 savestate **+8200 字节**（8192 数据 + 8 字节 ex-state 头） |
   | **M5** | `latch/mod.rs` 的 `power()` **不装 latch 写窗口**（`InstallWrite` / `HANDLER_LATCH_WRITE`） | **177 / 59** | 15 例全红：PRG 窗口 @final / CHR 窗口（PPU 侧）/ 状态体哈希 / savestate 哈希 / 存读往返 ⇒ latch 恒 0 ⇒ 映射不切换 |
   | **M6** | `mapper_latch_rust.cpp:275` 的 `FCEU_MemoryRand(g_wram,…)` 去掉 | **232 / 4** | **恰好是 3 个 `RAMInitOption≠0` 的 WRAM 用例**：C2（option 1，CNROM，+$6000 窗口哈希）+ A2（option 1）+ A4（option 3） |
   | **M7** | 电池登记从 **init 相位挪到 power 相位**（`addSaveGameBuf`） | **234 / 2** | **恰好是 C5 / C6 的 `battery (Cart)`**（0 → 1）⇒ 与 r4 写下的 V3 预期（"1/0 → 1/1"）**逐字一致** |

   ⇒ **M1/M2/M3/M4/M5/M6/M7 七条腿全部闭合**（每条都能让门禁变红、退出码非 0、
   还原后两档全绿 236/0）。
   ⇒ **M7 的机制**：`CartInfo::addSaveGameBuf` 在**有 cart 对象时**会转发到
   `cart_obj->addSaveGameBuf`（`src/cart.h:70-89`）⇒ init 相位 `cart_obj` 还是
   null ⇒ 只落 `CartInfo::SaveGame`（1/0）；power 相位 `cart_obj` 已存在 ⇒
   **双写**（1/1）⇒ 电池登记的**相位**因此可被门禁钉住。
   ⇒ ⚠️ **M5 的两个候选里只有一个能红**：漏装 `CartBW`（`$6000` 写窗口）**红不了**
   —— 15 个用例的程序只写 `$8000`，**从不写 `$6000`** ⇒ 该 op 目前**无覆盖**
   （登记为 §8.8 的窄观察，不在本批修）。

   **r1 写的腿表（保留作历史）**：

   | 腿 | 变异 | 预期红点 |
   |---|---|---|
   | **M1** | bus conflict 改成不掩码（或恒掩码） | U3 / C2 红 |
   | **M2** | `resync` 复用 `power`（复位 `latche`） | 读档后状态红 |
   | **M3** | iNES2 分支**也**注册 "WRAM" 标签（或反之不注册） | W1 存档哈希红 |
   | **M4** | UNROM 状态体 mirror 字节推导改成 `0x00` 恒定 | U1 状态体红 |
   | **M5** | power 期少装一个 handler（漏 `CartBW` 或漏 latch 写窗口） | 对应用例红 |
   | **M6** | 去掉 WRAM 填充（`FCEU_MemoryRand`） | WRAM 哈希红（`RAMInitOption=1/3`） |
   | **M7** | （r12 新增）电池登记相位 init → power | C5 / C6 的 `battery (Cart)` 红 |

4. 全量门禁：`ctest -LE perf` 不回归（**含** `mapper_byte_diff` 的 175 案）、
   Rust 全量 `cargo test --all-targets`、F11QA 123 项矩阵 grade 不退化。

**出口**：所有用例在两档下**逐字节一致**；**7 条变异腿（M1–M7）**全部能变红并还原。
⚠️ **UNIF 用例不在出口里**（R16 改为"登记为覆盖缺口"，理由见 §七 R16/R21/R22/R23）。

### P4 · 删除 legacy（这四个 mapper 的）+ 删临时开关

1. 删 `UNROMSync` / `CNROMSync` / `ANROMSync` / `CPROMSync`。
2. 四个 `*_Init` **完全**走 Rust 路径（不再有 legacy 分支）。
3. 删四个 legacy Cart 子类（`UnromCart` / `CnromCart` / `AnromCart` / `CpromCart`）
   及其 `save_mapper_state()` 实现。
4. **删临时开关**（`SDL.MapperBackend` 等价项 + `FCEUX11_MAPPER_BACKEND`）⇒ 终态无开关。
5. `Latch_Init` / `LatchPower` / `LatchWrite` / `LatchClose` / `StateRestore` /
   全部共享静态量 **保留**，供其余 26 块板使用（**这是本批最关键的一条红线**）。

**出口**：`grep -c "Latch_Init(" src/boards/datalatch.cpp` = **27 行**
（= **1 处定义 + 26 处调用**；⚠️ r12 实测：当前是 **31 行** = 1 定义 + 30 调用，
删掉本族 4 处调用后应是 27 行 ⇒ **r1 写的"= 26"差一**，那是把"调用数"当成了
"grep 行数"，r12 已更正）；
`grep "fceux11_mapper_latch_" src/` 只命中 `src/mapper_latch_rust.cpp` 一个文件；
`ctest -LE perf` 与 Rust 门禁全绿；**7 条腿（M1–M7）**全部能变红。

#### P4 实测读数（r14，2026-12-12）

| 判据 | 读数 |
|---|---|
| 全量构建（`-j 1` 串行） | **exit 0**（两次：删除后一次、变异腿跑完后复验一次） |
| `ctest -LE perf` | **58/58**（项数不减） |
| `mapper_latch_golden_test` | **236 / 0**（默认即 rust 档；legacy 档已不存在） |
| 开关确已消失 | 设 `FCEUX11_MAPPER_BACKEND=legacy` 结果同为 236/0 ⇒ 环境变量已无任何作用 |
| G1 | `grep -c "Latch_Init("` = **27** ✅ |
| G8 | `grep -rn "MapperBackend\|MAPPER_BACKEND" src/` = **空** ✅ |
| G2 | **调用点唯一**：`src/mapper_latch_rust.cpp`。⚠️ 字面 grep 另有 3 处非调用点命中（`.h` 的文档注释 + `src/rust/fceux11_rust.h` + `src/rust/target/fceux11_rust_mapper.h` 两个**生成头**）⇒ 该守卫的**字面写法自 P2 起就不可能为空**，判据应读作"只有一个 .cpp 调用它" |
| CI 同款 Rust 门禁 | **两条命令全绿**：10 crate `--all-targets` 全部 0 failed（mapper **109/0** · f11qa 184/0 · formats 160/0 · gba-core 249/0/**2 ignored** · debug 94/0 · media 52/0 · lua 54/0 · utils 51/0 · core 33/0 · rom-tests 2/0）+ GBA 隔离 **303/0/20 ignored** |
| **M1–M7 复核** | **七条全部变红（退出码 1），还原后均回到 236/0**，读数与 r10/r12 记录**逐字一致**：M1 **229/7**（U3+C4）· M2 **222/14**（读档后状态 + CNROM/CPROM CHR）· M3 **226/10**（恰 U2/C3/C4/C6/A3，每例 +8200 字节）· M4 **234/2**（恰 U4）· M5 **177/59**（15 例全红）· M6 **232/4**（恰 C2/A2/A4）· M7 **234/2**（恰 C5/C6 的 `battery (Cart)` 0→1） |
| 金标 | `golden_mapper/` · `golden_savestate_hashes.json` · `tests.json` **零改动** |
| 变异残留 | `grep -rn "MUTATION-" src/ tests/` **空**；工作树干净 |

**为满足 G8 额外改写的 4 处纯注释**（超出"只删 legacy"的字面范围，如实登记）：
`src/f11qa_bridge.cpp`、`src/drivers/Qt/config.cpp`、`src/drivers/Qt/fceuWrapper.cpp` 里
mapper 0 时期提到旧开关名的历史注释 + `src/ppu_class.cpp` 里引用 `CNROMSync` 的注释。
**只改措辞、零逻辑改动**；旧开关的确切名字保留在 `CHANGELOG.md` 与 mapper 0 的归档计划里。

⚠️ **流程教训（r14 新增）**：第一次跑自动化变异脚本时，**脚本崩在"变异已应用、还原未执行"之间**
（MSVC 构建输出的非 UTF-8 字节让 `subprocess` 解码抛异常）⇒ 工作树一度带着 `MUTATION-M1`，
靠 `git status` + `grep MUTATION-` 才发现并还原。⇒ **硬规则升级**：自动化变异脚本**必须**用
`try/finally` 保证还原（本次已改），且**提交前必须**再查一次 `MUTATION-` 残留与工作树洁净度；
这条是 r10"还原漏了一次"的**自动化变体**——手工流程会漏，脚本流程会崩，两者都要有兜底。

### P5 · 收口

- 计划移入 `docs/history/plans/`（内容冻结）。
- `CHANGELOG.md` 记一段；`AGENTS.md` 治理文档表加一行。
- **版本号不动**（业主另行决定）。

---

## 五、门禁与验收总表

| 门禁 | 命令 | 通过标准 |
|---|---|---|
| NES 侧 | `ctest --test-dir build -LE perf --output-on-failure` | 全绿，**项数不减少** |
| Rust 侧 | `cargo test --all-targets -p gba-core -p fceux11-core -p … -p fceux11-mapper --manifest-path src/rust/Cargo.toml` | 全绿，**0 failed**（⚠️ **ignored 有既有基线**：GBA 隔离那条 `cargo test -p fceux11-rust --no-default-features --features gba` 实测 **303 / 0 failed / 20 ignored**，`fceux11-utils` 那条 **249 / 0 / 2 ignored** ⇒ 判据是"**failed 不增**"，不是"ignored 为零"——**ignored 非零是既有状态**，不是本批引入） |
| GBA 隔离 | 同上（`fceux11-rust --no-default-features --features gba`） | 不回归 |
| 175 案状态体 | `mapper_byte_diff`（Rust 版） | 四条用例仍 PASS，**金标零改动** |
| 新冻结指纹 | `mapper_latch_golden_test` | 四板 × **15 用例**（r10 起），legacy/rust 两档逐字节一致（236 断言） |
| 存档金标 | `golden_savestate_hashes.json` | **零漂移**（不更新基线） |
| 变异腿 | 2 条（P0，已闭合，**14 用例基线下测得，legacy 删除后自动作废**） + **7 条（P3：M1/M2/M4 于 r10，M3/M5/M6/M7 于 r12，全部在 15 用例基线上闭合）** | 每条能变红（退出码非 0），还原后全绿 |

**P0 收口时的实测读数（2026-12-08）**：

| 项 | 读数 |
|---|---|
| 全量构建 | **exit 0** |
| `ctest -LE perf` | **58/58 全绿**（57 → 58，新增 `mapper_latch_golden_test`） |
| Rust 全量门禁 | **全绿，0 failed**（f11qa 184/0 · f11qa-utils 249/0/2 ignored · mapper crate 43/0 · 其余各 crate 全绿） |
| `mapper_latch_golden_test` | **207/207 全绿**（14 用例），两次捕获逐字节一致 |
| 变异腿 V1 / V2 | **202/5** 与 **197/10** ⇒ 已闭合，还原后 207/207（⚠️ **14 用例旧基线**上的读数；当前基线是 15 用例 / 236 断言 ⇒ **这两个数不是现基线的读数**，且 legacy 删除后这两条腿**自动作废** ⇒ **不重测**，理由见 r12） |
| legacy 源码残留 | `git diff src/boards/datalatch.cpp` **为空** |

⚠️ **门禁形态的教训**（来自 v2.0.9 审计）：CI 里"黄金存档漂移 / 布局对比 / 总线派发点漂移 /
热路径别名 / 板级直数组 / 基线漂移"共 6 项是 **PR-only**
（`if: github.event_name == 'pull_request'`）⇒ **push 到 main 不跑**。
⇒ **本批的 parity 锚必须做成 ctest 项**（每次 push 都跑），不能只依赖那 6 项。

---

## 六、反向守卫（与代码同提交）

| 编号 | 守卫 | 形式 |
|---|---|---|
| **G1** | 共享机制的用户数只许从 30 变到 26 | `grep -c "Latch_Init(" src/boards/datalatch.cpp` == **27**（1 定义 + 26 调用；r12 实测当前 31） |
| **G2** | C ABI 调用点唯一 | `grep -rn "fceux11_mapper_latch_" src/` 只命中 `src/mapper_latch_rust.cpp`（仿 GBA 三条守卫的写法） |
| **G3** | op kind 编号冻结 1..13 | Rust 单测 `op_kinds_are_stable_numbers()` 扩展到 13 个（本批不新增） |
| **G4** | `HANDLER_CART_BR` / `HANDLER_CART_BW` 仍为 0 | Rust 单测断言 |
| **G5** | 金标零改动 | `git diff --exit-code tests/fixtures/golden_mapper/ tests/fixtures/golden_savestate_hashes.json` |
| **G6** | 存档标签集合不变 | 读档后枚举 ex-state 名称，断言四块板的标签集合与 legacy 一致 |
| **G7** | 其余 26 块板零回归 | `mapper_byte_diff` 175 案全绿；`ctest` 项数不减 |
| **G8** | 终态无后端开关 | `grep -rn "MapperBackend\|MAPPER_BACKEND" src/ \| grep -v docs` 为空 |

---

## 七、风险与 kill criterion

| 编号 | 风险 | 缓解 | 触发即停的判据 |
|---|---|---|---|
| **R1** | `info->mirror` 与 `Cart::mirror_raw()` 取值可能不同 ⇒ UNROM 状态体第 1 字节错 | P0 捕获时**反推**（用 legacy 产出的 body 字节校对），不靠读码推断 | P0 捕获出的 body 与 `mirror_raw()` 推导不符 ⇒ 停下来改推导规则，不改金标 |
| **R2** | iNES2 分支的 init 期总线效果时序（`setprg8r` 在 Init 而非 Power） | Rust 分 `begin` / `power` 两个阶段 | P3 A/B 出差异且无法用"等价重排"解释 ⇒ 停 |
| **R3** | bus conflict 读时序（先读旧映射） | C++ 先取 `CartBR(A)` 再调 Rust | 同上 |
| **R4** | `HANDLER_CART_BR`/`BW` 同为 0 ⇒ 需要第三个 handler id | 新增 `HANDLER_LATCH_WRITE=1`，**不改**旧值（G4 守卫） | 若发现必须改旧值才能工作 ⇒ 停（说明 ABI 设计有洞） |
| **R5** | `Plan` 16 op 上限 | 实测最多 7 op | 若某板超过 16 ⇒ 停（说明阶段划分错了） |
| **R6** | ex-state 标签/长度错 ⇒ 存档布局不兼容 | §1.4 逐字复刻 + 守卫 G6 + 变异腿 M3 | P3 存档哈希红且判不出等价解释 ⇒ 停 |
| **R7** | WRAM 释放顺序 ⇒ 悬挂指针或泄漏 | Rust ctx 由**下一次 Init** 释放（mapper 0 同款）；Rust Init 额外释放 legacy `WRAM_owner` | ASan/LSan 报 ⇒ 停 |
| **R8** | `GameStateRestore` 是**全局单槽**，漏接 ⇒ 读档后映射不重放 | 独立 `resync` 入口 + 变异腿 M2 | 读档后行为不一致 ⇒ 停 |
| **R9** | 误删共享静态量 ⇒ 26 块板大面积崩 | 守卫 G1 + P4 逐项 diff | 任一非本族板行为变化 ⇒ 停 |
| **R10** | `FCEU_CheatAddRAM` 持裸指针 ⇒ ctx 释放过早则 cheat 表悬挂 | ctx 释放时机与 mapper 0 一致（下次 Init） | 同 R7 |
| **R11** | WRAM 初值依赖 `RAMInitOption` / `RAMInitSeed` ⇒ 双载顺序导致 PRNG 状态不对等 | 每次装载前显式播种 + `disableBatteryLoading=1`（mapper 0 铁律） | 变异腿 M6 红不出来 ⇒ 说明指纹没覆盖 ⇒ 停 |
| **R12** | plan op 表冻结 ⇒ 新能力不能加 | 本批已确认 13 个 kind 够用 | 需要加 kind ⇒ 停并单独裁决 |
| **R13**（r3，**r9 由 CI 关闭**） | **PPU `$2007` 探针的跨机稳定性** | 本机两次捕获逐字节一致；**CI F11QA #187（run `48043785604`，head `bc6cfcf`）= success** ⇒ 该门禁在 CI 上通过（`f11qa.yml:395` 的 ctest 是**严格版**，任一测试红则 job 红）⇒ **R13 关闭**。仍读不到"该测试 Passed"那一行（`output.summary` 为空、`/actions/jobs/{id}/steps` 对匿名返回空、job 日志需 admin），但**整个 job 绿**是更强的证据 | 若将来该门禁在 CI 上红：**先查探针跨机不稳，再查实现**，**不得直接改基线** |
| **R14**（r3） | **parity 预言机只证明"Rust == legacy"，不证明"legacy == 规范"** | NESdev 四页仍未取得（§8.1）⇒ 四块板的行为没有任何规范侧交叉核对 | 若业主想以规范为准，**须另立"按规范修正"专项**，不动本批 |
| **R15**（r4） | **规模分母曾被数错**：r3 的盘点把 `src/ines_bmap.h` 里的 `_Init` **出现次数**（270）当成了表行数 | 实测：bmap 表**真实行数 = 236**（`{"名字", 号, Init}` 形态），其中 **UNIF/UNL 族 15** ⇒ **iNES board 条目 = 221**；另有冻结金标 **152** 块板（`tests/fixtures/golden_mapper/*.bin`） | 引用"迁移进度百分比"时**必须写明分母**：iNES 条目 221（已迁 1 + 在途 4 = 5 ⇒ **2.3%**）还是金标板 152（5 ⇒ **3.3%**）。**分母不写明 = 无效读数** |
| **R16**（r6 立项，**r12 改判**） | **UNIF 装载路径零覆盖**：`src/unif_bmap.h` 把 ANROM / CNROM / CPROM / UNROM / UOROM 都指向**同一批 Init 函数** ⇒ Rust 路径**天然**覆盖 UNIF，但 **15 个指纹 ROM 全是 iNES** ⇒ UNIF 侧**没有任何 parity 锚** | r12 **实测做了**：在 `mapper_latch_golden_test` 里造了一枚标准 UNIF 容器（32 字节头 + MAPR/MIRR/BATR/PRG chunk）⇒ **装不上 / 装出来是空壳** ⇒ 三条 loader 缺陷（R21/R22/R23）**当场钉死** ⇒ UNIF 用例**在本批做不成** | ⇒ **r12 改判为"明确登记为覆盖缺口并写明后果"**（R16 原文允许的两条路之一）。**后果**：① 本批的 parity 锚**只覆盖 iNES 装载路径**；② UNIF 侧的 loader 行为**完全无锚** ⇒ 将来若有人改 UNIF 装载器，**本门禁不会红**；③ UNIF 的三处缺陷**必须另立专项**才能修（见 R21–R23）。⚠️ mapper 0 已有先例：**UNIF 板级生命周期被顶**（§7.1，业主裁决"保持等价"）⇒ UNIF 侧**不要顺手修** |
| **R17**（r6） | **`$6000` 窗口在非 iNES2 路径上**不是卡带 WRAM**：实测（2026-12-08）CNROM option 1 读 `$6000` 得全 `0xFF`（= WRAM），ANROM option 1 读全 `0x00`（**≠ WRAM**）⇒ 因为 `Bus::setup_prg_mapping`（`src/bus.cpp:545-573`）**只注册 chip、不装窗口**，而 `Bus::reset_mapping`（`src/bus.cpp:320-331`）把未映射页指向 `nothing` 相邻静态区 | 指纹字段已由 `wram` 改名为 **`win6000`**（**数值逐位比对完全一致**，只改键名）；卡带 WRAM 本身由**存档哈希**（"WRAM" ex-state）钉住 | **P2 的 C++ 侧必须照抄这个不对称**：非 iNES2 路径**不得**发 `setprg8r(0x10,0x6000,0)`（Rust 的 `begin()` 已经是对的：iNES2 发 3 个 op、其余 0 个 ⇒ 天然 parity） |
| **R18**（r6） | **`HANDLER_LATCH_WRITE` 到不了 C++ 侧**：cbindgen 把 `pub const` 发成 `#define`，而 `src/rust/build.rs` 的 `extract_body` **丢掉所有 `#define`** ⇒ 生成头里查不到该常量 | P2 的执行器用**字面量 1** + 注释指回 `plan.rs`；**真正的守卫是冻结指纹**（handler id 对不上 ⇒ latch 写不生效 ⇒ 指纹必红） | Rust 侧加 `HANDLER_LATCH_WRITE == 1` 的断言，把这个数字钉在 Rust 一侧 |
| **R19**（r8） | **本仓有 4 处与 NESdev 规格不一致**（D1–D4，见 §8.7）：CNROM 的 PRG-RAM 布局、AxROM/CPROM 的 bus conflict 支持 | 按 parity-first **一律不改**；已在 `docs/tech/cartridge.md` §2.5 登记对照表，Rust 侧注释同步标注 | 若将来要"按规范修正" ⇒ **另立专项**（改行为 ⇒ 重跑期望值评审 + 发版），**不在本批** |
| **R20**（r10） | **legacy 自己的死代码被复刻**：`datalatch.cpp:597-602` 的 `UnromCart::save_mapper_state()` 里，`switch (mirror_raw())` 的 case 位置上是**一条声明**（`uint8 raw = ...`）⇒ 该 `switch` **没有任何 case** ⇒ 体永不执行 ⇒ 状态体的 mirror 字节**恒为 `0x00`**（本意是按 header 推导 0x00/0x01/0xFF） | 本批**复刻 legacy 的实际输出**（恒 `0x00`），并在 `latch/uxrom.rs` 的文档注释里写明这段死代码的原文与后果 | ⚠️ **"修正"这个 legacy bug 是行为变更**（vertical 镜像的 UNROM 状态体字节会变）⇒ **须另立专项**，且会改 `golden_mapper/*.bin` 与本指纹 ⇒ **不在本批** |
| **R21**（r12 实测） | **UNIF 解析器丢弃标准 PRG/CHR chunk**：`src/rust/crates/fceux11-formats/src/unif.rs:856-871` 把 chunk id 的**第 4 字节当二进制下标**（`chunk_id[3] as usize` 且 `idx < 32`）⇒ 标准 UNIF 文件写的 `"PRG0"`（ASCII `'0'` = **48**）**不满足 `idx < 32`** ⇒ **整块 PRG/CHR 数据被静默丢弃** ⇒ 卡带**没有 ROM**。实测证据：装载日志里的 ROM MD5 = `d41d8cd98f00b204e9800998ecf8427e`（**空内容**的 MD5） | **登记，不在本批修**：修它 = 改**每一个 UNIF ROM** 的装载结果（从"装不上"变成"能装"）⇒ 是**用户可见的行为变更**，须另立专项 + 走发版评审 | ⚠️ 本仓**零个 `.unf` 夹具**（`glob **/*.unf` 无命中）⇒ 这条缺陷**至今没有任何门禁覆盖**。若将来修 UNIF 装载器，**必须同时补 `.unf` 夹具**，否则改完仍然无锚 |
| **R22**（r12 实测） | **UNIF 路径建了 mapper-0 cart 却从不初始化它**：`src/unif.cpp:74-80` 在 UNIF 装载末尾 `create_cart_for_mapper(0, …)` 并把 `Power/Reset/Close` 换成 Cartograph forwarder ⇒ 但 **mapper 0 的 Rust init（`NROM_Init`）从未跑过**（板级 Init 是 `UNROM_Init` 等）⇒ 该 cart 没有 ctx ⇒ 上电时报 **"mapper 0 rust: power without a context"** ⇒ **没有任何 PRG 映射** ⇒ 卡带跑不起来 | 同 R21：**登记，不在本批修**（修它 = 板级生命周期语义变更）。⚠️ 这也解释了**为什么 UNIF 侧的 latch 行为根本没法测**：板自己的 `Power` 被 forwarder 顶掉 ⇒ latch 写窗口从未安装 | ⚠️ 与 §7.1 的 mapper-0 先例同源（业主当时裁决"保持等价"）⇒ **但本次是三条缺陷叠加，不是单点** ⇒ 建议**整条 UNIF 装载路径一起立项** |
| **R23**（r12 实测） | **共享的 init 失败标志只由 `NROM_Init` 清零**：`mapper_init_failed()` 返回的是 mapper-0 Rust 的全局 `g_init_failed`（`src/mapper0_rust.cpp:244`），而 `clear_mapper_init_failed()` **只在 `NROM_Init` 里调**（`:144`）⇒ 任何**非 NROM** 板级 init 都不清它 ⇒ 一次失败装载会把标志留给**之后每一次装载** ⇒ `unif_load.cpp:121` 的 `if (mapper_init_failed()) return 1;` ⇒ **后续所有 UNIF 装载直接失败**（实测：C7/A5/P2 三个用例全部报 `UNIF board "…" failed to initialise.`） | **登记，不在本批修**（它改的是"装载失败会不会传染"的语义）。⚠️ 影响面**不限于 UNIF**：任何非 NROM 板级 init 失败后，下一次装载都会被判失败 ⇒ **一条失败可以连锁毒化整个会话** |

**总 kill criterion**：若 P3 的 A/B 出现**任何**无法用"机械且可证明等价"的改动消除的差异，
**停止本批**，把差异登记为独立缺陷，回到 P0 重新评估范围。

---

## 八、登记项（本批不做，但不许忘）

### 8.1 【r8 已关闭】NESdev 四个 mapper 专页：**已取得并已固化进知识库**

**取得过程**：直连与经代理 `http://127.0.0.1:7897` 均 **HTTP 403**（Cloudflare 整站拦）
⇒ 2026-12-08 由业主下载到 `C:\Users\ikrx2\Desktop\新建文件夹\`（仓库外）：
`UxROM`（含 UNROM 家族）、`CNROM`、`AxROM`、`CPROM`、`UNIF`、`MMC1`、`MMC3`。
⚠️ **UNROM 的页面在 NESdev 上叫 `UxROM`**（`UNROM` 会重定向过去）。

**已固化**（**下次不用重新下载**）：知识条目进
`docs/tech/cartridge.md` §1.5（四个 latch 家族的规格要点，含 bus conflict 的
submapper 语义表）+ §2.5（与本仓实现的逐条对照）+ §3.1（各页 oldid / 编辑日期 /
本地文件名）。**仓库只留 md**，HTML 快照留在仓库外。

**交叉核对结论：7 处一致 + 4 处偏差** ⇒ 偏差清单见 §8.7，**本批一律不改**。

### 8.2 C++ 注释错误：`// 21 bytes`（实为 17）

`src/boards/datalatch.cpp:591, 610, 623, 636, 649`（含 `out.reserve(21)` 与
`return out; // 21 bytes`）。**实测状态体 17 字节**，金标 33 = 16 + 17 佐证。
⇒ **登记不改**（parity 口径下改注释虽无害，但本批不动 legacy 代码，减小 diff 面）。

### 8.3 `Latch_Init` 的 `submapper` 静态量不是死变量

`M78Sync`（`:289`）会读它 ⇒ **绝不可**在清理共享静态量时误删。

### 8.4 `addrlatch.cpp` 的同名机制

`src/boards/addrlatch.cpp:65` 另有一份**完全独立**的 `Latch_Init`（自己的 `latche`
于 `:24`）。本族迁移**不涉及**它；若将来做"addrlatch 族"迁移，须单独立项
（它有 `readfunc` 参数、读处理器等本族没有的维度）。

### 8.5 `ANROM` 的写窗口注释

`datalatch.cpp:187-191` 说明 AxROM 的写窗口曾为 `$4020-$FFFF`，现改为 `$8000-$FFFF`
（blargg `$6000` 协议需要 RAM 窗口）。⇒ 这是**已修的历史缺陷**，
本批只需复刻现状，**不得回退**。

### 8.6 【P0 期间的自我纠错 + 一条窄观察】NES 2.0 头字段：**不是**缺陷；但 byte 9 高半字节的用途与本仓 PRG 分支的触发条件不一致（**未实测**）

> ⚠️ **本条在 r3 被推翻过一次**：r2 曾把"本仓 NES 2.0 头字段整体偏移了一个字节"
> 记成**加载器缺陷**。那是**我的规格记忆错误**，不是仓库的错。
> 依据是业主本地快照 `C:\Users\ikrx2\Desktop\新建文件夹\NES 2.0 - NESdev Wiki.html`
> 的权威原文。**别照 r2 的说法做。**

**权威口径（NESdev "NES 2.0" 页，本地快照原文）**：

| 字节 | 规范 | 本仓实现 | 判定 |
|---|---|---|---|
| 9 | D3..D0 = PRG-ROM 尺寸高位（与 byte 4 合成 12 位，16 KiB 单位）；**D7..D4 == `$F` 时改用指数-乘数记法** | `cart.rs:83-95` 读 byte 9 低半字节作 PRG 高位 ✓ | 位置对 |
| 10 | PRG-(NV)RAM 尺寸：低半字节 = PRG-RAM 移位计数，高半字节 = PRG-NVRAM 移位计数；**"64 << shift count" 字节** | `ines.rs:562-571` 读 `hdr.ram_size`（byte 10），公式 `64 << shift` ✓ | **逐字一致** |
| 11 | CHR-(NV)RAM 尺寸，同上 | `ines.rs:562-571` 读 `hdr.vram_size`（byte 11），同公式 ✓ | **逐字一致** |
| — | 指数-乘数记法：**实际 PRG 尺寸 = `2^E * (MM*2+1)` 字节**，E = byte 4 的 bit7..2（0-63），MM = bit1..0 | `cart.rs:91-93` 算 `(1<<e)*(MM*2+1)` 再 `>>14` 换成 16 KiB 单位 ✓ | **公式正确** |

⇒ **本仓的 PRG-RAM / CHR-RAM 字节位置与移位公式与规范逐字一致**。
P0 期间 U2 一度"装不上"，根因是**我自己的测试把 PRG-RAM 移位计数写进了 byte 9**
（规范里 byte 9 是 PRG-ROM 高位尺寸 ⇒ 加载器据此以为 PRG 有 `4 | (1<<8) = 260` 个 bank
⇒ 文件不够大 ⇒ 拒绝装载）⇒ **加载器的行为是对的**。
现已按规范改正（byte 9 = 0、byte 10 = PRG-RAM、byte 11 = CHR-RAM）。
⇒ **补记（r7）**：**修正 byte 9/10 之后，U2 就是一枚规范合法的 NES 2.0 ROM 了**
（顾问 r2 轮次当时的前提"U2 不合规范"已被这次修正**取代**，不再是有效约束）。

**剩下的窄观察（未实测，不阻塞本批）**：规范说指数-乘数记法由 **byte 9 的高半字节**
`== $F` 触发；本仓的 **PRG 分支**判的是 **低半字节**
（`cart.rs:86-88`：`let upper = h.upper_rom_vrom_size & 0x0F; if upper != 0x0F {…}`），
而 **CHR 分支**判的正是高半字节（`cart.rs:121`）。⇒ 两分支的触发条件不一致。
**未实测**：没有构造 byte 9 高半字节 = `$F` 的 ROM 去验证实际后果，
也不排除是刻意为之。⇒ **登记为待核项**，若要核须另立小专项（与本批无关，
不属 mapper 面）。**本批不动它。**

### 8.7 【r8】NESdev 规格 vs 本仓现状：7 处一致 + **4 处偏差（D1–D4）**

来源：NESdev `UxROM`(oldid 24147) / `CNROM`(24774) / `AxROM`(24152) / `CPROM`(1200)，
逐条核对表见 `docs/tech/cartridge.md` §2.5。

**一致（7 处）**：① UxROM 的 `$8000` 可切 / `$C000` 固定末 bank；② submapper 2 =
AND 型冲突（我们的 `ines2 && submapper==2` 规则**与规范逐字一致**）；③ 冲突定义为
"V & 被写地址处的 PRG-ROM 内容"（= 我们的 `V & CartBR(A)`）；④ AxROM 整段 32K 可切；
⑤ AxROM 的 bit4 选 single-screen A/B；⑥ CPROM 的 4K CHR 四 bank、`$0000` 固定；
⑦ CPROM 的 16 KiB CHR RAM 覆盖。

**偏差（4 处，一律不改）**：

| # | 规范 | 本仓（legacy） | 性质 |
|---|---|---|---|
| **D1** | CNROM 的 PRG-RAM **仅 Hayauchi Super Igo** 有 2 KiB，且**镜像三次** | 恒给 **8 KiB 线性** WRAM | legacy **有意**（Hayauchi 兼容）；代价：`$6800` 以后不再镜像 |
| **D2** | AxROM 的 PRG RAM **None** | 恒给 8 KiB（`wram=1`） | legacy **有意**（blargg `$6000` 结果协议需要 RAM 窗口） |
| **D3** | AxROM 的 submapper 2 = AND 型冲突 | `busc = 0` ⇒ 恒不模拟 | 实体 ANROM 确无冲突，但 AMROM/AOROM 有 |
| **D4** | CPROM **恒有** bus conflict | `busc = 0` ⇒ 恒不模拟 | 规范明写 "Subject to bus conflicts: Yes" |

⇒ **处置口径**：本批是 **parity-first（与 legacy 逐字节一致）**，"按规范修正"会改行为
⇒ 要另立专项、改期望值、走发版评审。⇒ **登记不改**（R19）。
⇒ ⚠️ 但这四条**必须写进 Rust 侧的注释**：否则下一个读 Rust 代码的人会以为
"恒不模拟 CPROM/AxROM 冲突"是设计选择，而不是历史遗留。

### 8.8 【r12】M5 实测带出的一条窄观察：`$6000` 写窗口（`CartBW`）**无覆盖**

- M5 的两个候选里，**漏装 `CartBW`（`$6000-$7FFF` 写窗口）这条腿红不了** ——
  15 个用例的 6502 程序只写 `$8000`（latch），**从不写 `$6000`** ⇒
  `power()` 里那个 `InstallWrite(CART_BW, 0x6000, 0x7FFF)` op **目前没有任何断言钉住它**。
- ⇒ **登记，不在本批修**：要钉住它，就得让程序往 `$6000` 写一次；而那会改动**既有 15 个
  用例的行为** ⇒ 冻结指纹要整体重捕获 ⇒ 违反"只增不改" ⇒ 只能**新增**一个写 `$6000`
  的用例，但程序模板是所有用例共用的 ⇒ **工作量与收益都要另议**。
- ⇒ 影响：若将来有人误删那个 op，**门禁不会红**。属"窄"，登记备查。

### 8.9 【r13】Rust latch 的 init 失败**不会让装载失败**（与 mapper 0 的契约不一致）

- `src/mapper_latch_rust.cpp` 的 `g_init_failed` / `g_last_plan_len` / `g_last_plan_errors`
  在**匿名命名空间**里，**全仓无读者**（只写不读）⇒ Rust 路径的 create / begin / power /
  write / resync 失败**只打 `FCEU_PrintError`**，装载照常继续（留下半初始化的卡带）。
- mapper 0 的对应契约是**失败即装载失败**：`src/ines_init.cpp:99` 与 `src/unif_load.cpp:121`
  **两个 loader 都查** `fceu11::mapper_init_failed()`（不止 UNIF）。
- ⚠️ **接线前必须先看 R23**：`clear_mapper_init_failed()` **只在 `NROM_Init` 里调**
  （`src/mapper0_rust.cpp:144`）⇒ 若把 latch 的失败写进那个共享标志，**一次 latch 失败会
  连锁毒化后续所有装载**（R23 的机制从"非 NROM 板"扩大到本族四块板）。
- **业主裁决（2026-12-11，r13）：P4 不接线**，登记为独立小项。理由：① 它不是 P4 引入的
  （rust 档自 P2 起如此），15 个用例全绿说明正常路径不触发；② 接线要么碰
  `mapper0_rust.{h,cpp}`（共享标志 + 需新增 setter），要么改两个 loader ⇒ 超出 P4
  "只删 legacy + 开关"的改动范围；③ 该分支**无门禁覆盖**（造不出失败用例）⇒ 仓促接线等于
  新增一条测试抓不到的分支，与本批"每条能力都要有变异腿"的纪律相悖；④ P4 的价值是删
  脚手架，混入语义变更会让"删除"这一步的归因变脏。
- ⇒ **后续小项的前置条件**（缺一不可）：① 在 `LatchRustInit` 开头清标志，或先修 R23 的
  清零位置；② 给失败路径配一条**可红**的锁（否则仍是哑弹）；③ 单独提交、单独评审。

---

## 九、变更记录

| r | 日期 | 内容 |
|---|---|---|
| **r1** | 2026-12-08 | 立项。顾问审校架构裁决；实测事实底座（§一）；给出 A/B/C 三方案与裁决建议 **C**；业主待裁决 Q1/Q2/Q3；阶段编排 P0–P5 成型。**未写任何实现代码。** |
| **r2** | 2026-12-08 | **业主裁决：Q1 = C（共享核心 + 四块板各一个独立模块）· Q2 = 同批一次迁完 · Q3 = 全局一个开关。** P0 落地：新门禁 `mapper_latch_golden_test`（12 用例 / 153 断言）+ 冻结指纹 `golden_mapper_latch_fingerprint.json`，**两次捕获逐字节一致**。P0 期间实测钉死四件事（§四 P0）：bus conflict 生效可观测、存档标签分叉体现在存档长度、iNES2 强制 WRAM 生效、**CHR 探针必须走 PPU `$2007` 而非 CPU 读窗口**。⚠️ r2 当时把"NES 2.0 头字段偏移一个字节"记成了**加载器缺陷** —— 该结论在 r3 被推翻（见下）。 |
| **r3** | 2026-12-08 | **顾问审校 P0 产出，四条意见全部落实**：① **推翻 r2 的 §8.6** —— 用业主本地 NESdev 快照（`NES 2.0 - NESdev Wiki.html`）逐条核对后确认：byte 10 = PRG-(NV)RAM、byte 11 = CHR-(NV)RAM、移位公式 `64 << shift`、指数-乘数公式 `2^E*(MM*2+1)` **本仓全部与规范逐字一致**；U2 装不上是**我的测试把 PRG-RAM 写进了 byte 9**，加载器的行为是对的 ⇒ §8.6 改写为"自我纠错 + 一条**未实测**的窄观察（byte 9 高半字节的触发条件，PRG 分支判低位而 CHR 分支判高位）"，**不再声称加载器有缺陷**。② **补电池用例**：新增 C5（非 iNES2 的 `battery` 分支）与 C6（iNES2 的 `battery_wram_size` 分支），并加**电池登记相位探针**（`CartInfo::SaveGame.size()` + `Cart::save_games().size()`）⇒ 实测 legacy 两例均 **1/0**（只落 `CartInfo::SaveGame`）⇒ 钉住"init 期登记"。③ **补 R13**（PPU `$2007` 探针只在本机验过稳定性，CI 未验，首次 CI 红须先查探针再查实现）与 **R14**（parity 只证 Rust==legacy，不证 legacy==规范）。④ 上游快照 `fceux-master` 已不在本机，无法与上游逐字比对 ⇒ 一切以本地 NESdev 快照为准。**P0 收口读数**：14 用例 / **207 断言全绿**、两次捕获逐字节一致、`ctest -LE perf` **58/58**、变异腿 V1 **202/5** 与 V2 **197/10**（14 用例指纹下重测）、legacy 源码 `git diff` 为空。 |
| **r4** | 2026-12-08 | **CI 绿**（F11QA #186 = success，44.9 分钟；Deploy Pages #433 = success）。**顾问复审提出 6 条，全部落实**：① **"R13 已关闭"是未经证实的** —— 实测 `f11qa.yml:395` 的 ctest 步骤是 CMake 驱动的全量 `-LE perf` 且为严格版、job 绿 ⇒ 推理链完整，但 `output.summary` 为空、`/actions/jobs/{id}/steps` 对匿名返回空、job 日志需 admin ⇒ **"该测试 Passed"的直接工件读不到** ⇒ R13 降级为"**实质关闭 / 直接工件待 admin 复核**"。② **规模分母数错**：`_Init` 出现次数（270）≠ 表行数 ⇒ 真实 **236 行**（iNES **221** + UNIF/UNL 15），金标 **152** 块 ⇒ 新登记 R15（引用百分比必须写明分母）。③ **P1 设计未经顾问评审**（顾问连续三次空返回）⇒ §四 P1 改为"**我的记录与推理，非顾问裁决**"，并把设计定稿（核心不表驱动 / ABI 只一份 8 符号 / WRAM 由 Rust 拥有但**引擎登记必须在 init 相位**）+ 出口判据精确化（`git diff --stat -- 'src/' ':!src/rust'` 为空）。④ **捕获模式曾会就地覆盖已提交基线** ⇒ 已硬化：`FCEUX11_LATCH_GOLDEN_CAPTURE=1` 改写**候选文件** `golden_mapper_latch_fingerprint.captured.json`（并入 `.gitignore`），**基线永不被覆盖**（实测捕获前后基线 SHA256 不变）。⑤ **P3 的第三条变异腿（电池登记相位）预期读数写死**：V3 = 把 `addSaveGameBuf` 从 init 挪到 power ⇒ **205 passed / 2 failed**，红点必须**恰好**是 C5/C6 的 `battery (Cart)`（1/0 → 1/1）。⑥ `FCEUX11_LATCH_GOLDEN_CAPTURE` 经查**只出现在测试源码**，`f11qa.yml` 与 `tests/CMakeLists.txt` 都没有 ⇒ CI 不会触发覆盖。 |
| **r5** | 2026-12-08 | **P1 完成**。Rust 侧新增 `latch/`（共享核心 `mod.rs` + **四个独立板模块** `uxrom/cnrom/axrom/cprom`）与 `ffi_latch.rs`（8 个 C ABI 符号）。**C++ 侧一行未动**（`git diff --stat -- 'src/' ':!src/rust'` 为空）、mapper 0 的 `nrom.rs`/`state.rs`/`ffi.rs` **零改动**、`plan.rs` **仅 +11 行**（新增 `HANDLER_LATCH_WRITE = 1`）、`lib.rs` **仅 +5 行**（2 个 `pub mod` + 模块图）。**读数**：mapper crate **105/0**（原 43 + 新 62）；CI 同款 Rust 全量（10 crate）**全部 0 failed**；GBA 隔离 **303/0**；C++ 全量构建 **exit 0**（1099 目标，cbindgen 生成头未破坏 C++）；`ctest -LE perf` **58/58**。**cbindgen 生成头已含 8 个新符号**，`LatchSpec`/`LatchInit` 为干净 C 兼容布局 ⇒ P2 可直接调用。**过程中我自己踩的三个坑**：`LatchInit` 尺寸算成 32（实际 **40**，`latche_ptr` 的 8 字节对齐插洞）；一条单测在 `close` 后又用裸指针 ⇒ use-after-free（改用 `close()` 方法不 free）；`8192 & 0xFF` 在 u8 上下文里字面量越界。⚠️ **r4 写的"plan.rs / lib.rs 零改动"被自己推翻**（它们必须动）⇒ 出口判据改为"**只增不改**"，并立规矩：**P2 起，出口判据先写"允许的改动范围"再写"必须为空的检查"，不写"零改动"这种绝对句**。 |
| **r6** | 2026-12-08 | **顾问复审 P1 产出，6 条全部落实**，其中两条是**我的实质错误**：① **"WRAM 存档标签的不对称分叉写在 Rust 核心里"是错的** —— `AddExState` / `addSaveGameBuf` 是**只有 C++ 能调的引擎 API**（`plan.rs` 的 13 个 op kind 里没有 `AddExState`）⇒ Rust 核心只负责**决定 `wram_enabled`**（含 iNES2 强制规则），**"哪个分支注册 WRAM 标签"是 P2 的 C++ 侧规则**。⇒ P1 提交信息里的那句话作废，以本条为准。② **ANROM 的 `$6000` 窗口没有 plan op** ⇒ 实测查清：`Bus::setup_prg_mapping`（`src/bus.cpp:545-573`）**只注册 chip、不装窗口**；legacy 只在 **iNES2 分支**发 `setprg8r(0x10,0x6000,0)` ⇒ **非 iNES2 路径的 `$6000` 读的是 `reset_mapping` 指向的 `nothing` 相邻静态区**（`src/bus.cpp:320-331`）。实测佐证：CNROM option 1 读全 `0xFF`（= WRAM）、ANROM option 1 读全 `0x00`（≠ WRAM）⇒ ⇒ **Rust 侧仍可自己持有 WRAM**（P1 设计成立），且 `begin()` 与 legacy 逐条一致（iNES2 发 3 op、其余 0 op）⇒ 天然 parity。**但指纹字段名有误导** ⇒ 已把 `wram` 改名 **`win6000`**（**数值逐位比对完全一致**，只改键名），卡带 WRAM 本身由**存档哈希**钉住。③ **UNIF 零覆盖**（`src/unif_bmap.h` 把 ANROM/CNROM/CPROM/UNROM/UOROM 指向同一批 Init）⇒ Rust 路径天然覆盖 UNIF，但指纹是纯 iNES ⇒ 登记 **R16**。④ **`HANDLER_LATCH_WRITE` 到不了生成头**（cbindgen 发 `#define`，`build.rs` 的 `extract_body` 丢 `#define`）⇒ 登记 **R18**：P2 用字面量 1，守卫靠冻结指纹。⑤ **`latche_ptr` 别名**：补 Rust 单测"经裸指针写入 ⇒ API 可见"（模拟存档加载器写回）⇒ **miri 未跑**（本机无 nightly/miri 环境，标注为未实测）。⑥ 补 **`MAX_PLAN_OPS` 余量单测**（4 板 × WRAM 开关 × NES2 开关 ⇒ `power()` 为 `Ok` 且 `plan.len <= 16`）。**读数**：mapper crate **107/0**（+2 新单测）；指纹改名后 **207/207** 全绿、**数值逐位一致**。 |
| **r7** | 2026-12-08 | **顾问复审第 5 轮**：P2 专项评审**连续两轮没有给出**（返回的是同一份"未决项清单"）⇒ 按顾问自己的指示，**先写下 P2 的全部决策并标注"未经评审"**（§四 P2 的决策表 + 出口判据）。顾问这轮的三条实质意见全部落实：① **电池两条分支判的是不同字段** —— legacy 非 iNES2 分支用 `info->battery`（`:122-124`）、iNES2 分支用 `info->battery_wram_size`（`:111-114`）⇒ **iNES2 的 trampoline 不得用 `LatchInit.battery`**（那是头的电池位）⇒ 已写进 P2 决策表，并同步改进 Rust 侧文档注释。② **`latch/mod.rs` 的文档还在说"Rust 复刻 WRAM 标签分叉"** ⇒ 已改写为"**该分叉是 C++ 侧工作**（`AddExState`/`addSaveGameBuf` 只有 C++ 能调），Rust 只决定 `wram_enabled`"；计划 §四 P1 的单测清单里同一条错误表述也一并修正。③ **R18 声称的 `HANDLER_LATCH_WRITE == 1` 断言此前只写在计划里、没真加** ⇒ **现已补上**（`plan.rs` 两条新断言：latch handler id == 1、cart handler id 仍为 0）⇒ mapper crate **109/0**。另：门禁表的 Rust 判据原写"零 ignored"，实测 GBA 隔离那条是 **303 / 0 / 20 ignored**、`fceux11-utils` 是 **249 / 0 / 2 ignored** ⇒ 判据改为"**failed 不增**"并记录既有 ignored 基线。P3 的用例矩阵从 8 条补成**实际的 14 条**。⚠️ **仍未闭环**：R13 缺直接工件、R16（UNIF）无用例无变异腿、miri 未跑 ⇒ 三项一律标注**未实测**。 |
| **r8** | 2026-12-08 | **NESdev 页面已取得并固化进知识库**（业主下载 UxROM / CNROM / AxROM / CPROM / UNIF / MMC1 / MMC3；⚠️ **UNROM 的页面在 NESdev 上叫 `UxROM`**）。知识进 `docs/tech/cartridge.md` §1.5（四个 latch 家族的规格要点 + **bus conflict 的 submapper 语义表**）+ §2.5（与本仓逐条对照）+ §3.1（各页 oldid / 编辑日期 / 本地文件名）⇒ **下次不用重新下载**；README 索引与来源声明同步。**§8.1 关闭**。**交叉核对结论：7 处一致 + 4 处偏差** ⇒ 新增 **§8.7**（D1–D4 清单与处置口径）与 **R19**：D1 CNROM 的 PRG-RAM 布局（规范：仅 Hayauchi 有 2 KiB 且镜像三次；本仓：恒 8 KiB 线性）· D2 AxROM 的 PRG RAM（规范：None；本仓：恒 8 KiB，为 blargg `$6000` 协议）· D3 AxROM 的 submapper 2 冲突（规范：AND 型；本仓：恒不模拟）· D4 CPROM 的冲突（规范：恒有；本仓：恒不模拟）⇒ **一律不改**（parity-first），但**必须写进 Rust 侧注释**，免得后人误以为是设计选择。另：**submapper 2 = AND 型冲突**这条证实了我们的 `bus_conflict = ines2 && submapper==2` **与规范逐字一致**；CNROM 的"冲突 = V & 被写地址处的 PRG-ROM 内容"也证实了 `V & CartBR(A)` 的写法；AxROM 的"整段 32K 可切"与"bit4 选 single-screen A/B"、CPROM 的"4K 四 bank、`$0000` 固定"全部与本仓一致。 |
| **r9** | 2026-12-08 | **P2 完成**（业主指示"不等 CI，继续推进 P2"）。新增 `src/mapper_latch_rust.{h,cpp}`（**唯一** `fceux11_mapper_latch_*` 调用点）+ `src/boards/datalatch.cpp` 的四个 `*_Init` 分派 + 注册表四个 factory 按开关选 Cart + `Latch_Init` 顶部释放残留 Rust 上下文 + 导出 `LatchReleaseLegacyWram()` + `src/CMakeLists.txt` 加源文件。**读数：legacy 档 207/207、rust 档 207/207** ⇒ **Rust 路径与 legacy 在同一份冻结指纹上逐字节一致**（P3 的核心验收提前达成）；Rust 门禁全部 0 failed（mapper crate 109/0）。**一处对 r7 决策表的修正**：r7 写的是"四个 Rust Cart 子类"，实际实现**只做一个 `RustLatchCart`** —— 板身份在 Rust 上下文里，C++ 侧再分四份只是样板；`RustLatchCart` 继承 `MapperStrategyA`（于是 `on_reset` 与 legacy 的四个 Cart 一样转发到同一个 legacy Reset 指针；装载器在 Init **之后**才建 Cart ⇒ 捕获到的 `Power/Reset` 与 legacy 一致）。**自查修掉的编译错误**：`RustLatchWrite` 在 `apply_op` 之后才定义 ⇒ 补前置声明。**P3 仍未完成**：缺 6 条变异腿（M1–M6，证明 Rust 侧每条能力有牙）与 R16 的 UNIF 用例。 |
| **r10** | 2026-12-09 | **P3 双载核心达成**：补**两处覆盖缺口**（① **存档往返探针**：原指纹只存不读 ⇒ 读档缺陷一条都红不了；② **U4 用例**：原 14 用例的 header mirror 位全 0 ⇒ UNROM 状态体那个字节的**非零分支从未被测**）⇒ 基线重捕获 **14 → 15 用例、207 → 236 断言**，**逐值比对证明既有 14 个用例的 14 个字段差异数 = 0**。**Rust-only 变异腿 M1（bus conflict 掩码）= 229/7 · M2（resync 语义）= 222/14 · M4（UNROM mirror 字节按 header 推导）= 234/2**，全闭合。⚠️ **M4 抓到我在 P2 引入的一个真实 parity 缺陷**：Rust 按"正确推导"给 `0x01`，legacy 的 `switch (mirror_raw())` 是一条**声明**顶在 case 位置 ⇒ 体永不执行 ⇒ 恒 `0x00` ⇒ 按 parity-first **复刻 legacy**（恒 `0x00`）+ 注释写明 + 新登记 **R20**。**流程教训**：M4 的变异**还原漏了一次** ⇒ 立硬规则"还原后必须重建 + 复验两档 + 确认无 `MUTATION-` 残留，才能提交"。 |
| **r11** | 2026-12-10 | **CI 抓出本地流程的漏洞**：F11QA **#190** 红在 `cargo test` 步（`latch::tests::the_unrom_mirror_byte_follows_the_header_mirror` 仍断言 `0x01`），而同轮 ctest 58/88、R4 gate、F11QA 矩阵 grade B / pass_to_fail=0 全绿 ⇒ 根因是**Rust 的 `#[cfg(test)]` 代码不在 C++ 目标的编译路径里** ⇒ 改 Rust 源码后只重建 C++ 目标 ⇒ 该单测**在本地从未被编译**。⇒ 修法：单测期望改 `0x00` 并改名 `the_unrom_mirror_byte_is_pinned_to_zero`；**立硬规则：改任何 Rust 源码 ⇒ 必须单独跑 `cargo test`（含全 workspace）**。本地读数：mapper crate 109/0、Rust 全量 10 crate 全部 0 failed、ctest **58/58**。 |
| **r12** | 2026-12-10 | **P3b（P3 收口补完）**，业主授权"按 P3b 全做"。① **基线复核**：`ctest -LE perf` **58/58**（30.65 s）、Rust 全量 **0 failed**（mapper crate 109/0）、双档 **236/0**。② **四条新腿全部闭合**（打的是**新实现** ⇒ P4 后依然有效）：**M3**（iNES2 分支也注册 "WRAM" 标签）= **226/10**，红点恰是 U2/C3/C4/C6/A3 的 savestate（每例 +8200 字节）；**M5**（power 期不装 latch 写窗口）= **177/59**，15 例全红；**M6**（去掉 WRAM 填充）= **232/4**，红点恰是 C2/A2/A4；**M7**（电池登记 init → power，**新增**）= **234/2**，红点恰是 C5/C6 的 `battery (Cart)`（0 → 1）⇒ **与 r4 写下的 V3 预期逐字一致**（V3 因此作废，由 M7 承接）。⇒ **P3 出口达成：M1–M7 七条腿全闭合**。③ ⚠️ **R16 改判**：UNIF 用例**实测做不成** —— 造了标准 UNIF 容器后当场钉死三条 loader 缺陷：**R21**（Rust UNIF 解析器把 chunk id 第 4 字节当**二进制下标** ⇒ 标准 `"PRG0"`（ASCII 48）被丢弃 ⇒ **整卡无 ROM**，实测 ROM MD5 = 空内容的 MD5）、**R22**（UNIF 路径建 mapper-0 cart 却**从不初始化**它 ⇒ 上电报 "power without a context" ⇒ 无任何 PRG 映射）、**R23**（共享 init 失败标志**只由 `NROM_Init` 清零** ⇒ 一次失败装载**连锁毒化**后续所有装载）⇒ **R16 改为"登记为覆盖缺口并写明后果"**（R16 原文允许的两条路之一）⇒ **UNIF 用例已从测试里撤除**，缺陷登记在案，**修它须另立专项**（改行为 ⇒ 走发版评审）。④ **账对齐**：V1/V2 标注为"14 用例旧基线读数 + legacy 删除后自动作废"（**不重测**，理由入档）；`Latch_Init(` 计数口径由 "26" 更正为 **27 行**（1 定义 + 26 调用，r12 实测当前 31）；U4 的表述由"覆盖 `0x01` 分支"更正为"覆盖 `mirror_raw == 1` 的**输入**分支，**输出恒 `0x00`**"（R20）；新增 §8.8（`$6000` 写窗口 `CartBW` op **无覆盖**的窄观察）。⑤ **门禁自身两处改进**（都随本批提交）：失败行**带用例 ID**（此前只能靠猜归属红点）、把**引擎错误消息接到 stdout**（此前 loader 失败是**无声**的 —— R21–R23 就是靠这条才看清的）。 |
| **r13** | 2026-12-11 | **P4 前置清理 + 一项裁决**（业主点头"先清理、再执行 P4 删除"）。① **计划陈旧头更正**：STATUS 由"业主待裁决 / 本批尚未写任何实现代码"改为"P0–P3 已完成、P4 待执行"；§二.4 表头改为"业主裁决（r2 已定）"；P0 与 P2 的 **207/207 读数标注为 14 用例旧基线的历史读数**（现基线 **15 用例 / 236 断言**，2026-12-11 本机复核 legacy 与 rust 两档均 236/0）；坐标口径补 `main @ 6d459d1`。② **`latch/uxrom.rs` 的一条单测名与断言相反** —— `the_mirror_byte_follows_the_header_mirror` 断言的全是 `0x00`；CI #190 当时抓出并改名的是 `latch/mod.rs` 那条，**这条漏了** ⇒ 改名 `the_state_mirror_byte_ignores_the_header_mirror`。③ **`LatchSpec.mirror` 补注释**：它**不是** `Cart::mirror_raw()`，而 `Cart::set_mirror()` 全仓**只有 `src/unif.cpp:88` 调用** ⇒ iNES 路径上 `mirror_raw()` 恒为默认 0、本字段是头值；今天无害（输出钉死 `0x00`，R20），但若将来"修 R20"，两条输入源会给出不同字节。④ **新登记 §8.9**：Rust latch 的 init 失败**不会让装载失败**（`g_init_failed` 只写不读），与 mapper 0 的契约不一致；**业主裁决 P4 不接线**（接线会放大 R23 的毒化、且该分支无门禁覆盖），登记为独立小项并写明三条前置条件。**本轮未动任何引擎行为。** |
| **r14** | 2026-12-12 | **P4 完成**（业主点头"先清理、再执行 P4 删除"）。① **删除**：四个 legacy sync（`UNROMSync`/`CNROMSync`/`ANROMSync`/`CPROMSync`）+ 四个 legacy Cart 子类（`UnromCart`/`CnromCart`/`AnromCart`/`CpromCart` 及其 `save_mapper_state()`）+ 后端开关（`latch_rust_backend_enabled()` 与 `FCEUX11_MAPPER_BACKEND`，含 `<cstdlib>`）；四个 `*_Init` 变纯 trampoline（loader 表 `ines_bmap.h`/`unif_bmap.h` **零改动**），四个 factory 直接产 `RustLatchCart`。**保留**：`Latch_Init`/`LatchPower`/`LatchWrite`/`LatchClose`/`StateRestore` + 全部共享静态量 + 两处跨后端 WRAM 释放（其余 26 块板仍走 legacy）。② **门禁**：全量构建 exit 0、`ctest -LE perf` **58/58**、指纹 **236/0**（默认即 rust 档）、G1 = **27**、G8 = 空、CI 同款两条 `cargo test` 全绿（mapper 109/0 · GBA 隔离 303/0/20 ignored）、金标零改动。③ **M1–M7 七条腿在删除后复核全部变红（退出码 1）且读数与 r10/r12 逐字一致**（229/7 · 222/14 · 226/10 · 234/2 · 177/59 · 232/4 · 234/2），还原后均 236/0 ⇒ **legacy 删除没有削弱任何一条腿的判别力**。④ **两处出口判据口径如实登记**：**G2 的字面 grep 自 P2 起就不可能为空**（`.h` 文档注释 + 两个**生成头**）⇒ 判据应读作"只有一个 .cpp 调用它"；**G8 需额外改写 4 处 mapper 0 时期的历史注释**（`f11qa_bridge.cpp` / Qt `config.cpp` / Qt `fceuWrapper.cpp` / `ppu_class.cpp`，纯注释零逻辑）。⑤ **§8.9 的裁决已执行**：P4 **未**把 Rust latch 的 init 失败接到 loader。⑥ **流程教训**：自动化变异脚本崩在"变异已应用、还原未执行"之间（构建输出非 UTF-8 致 `subprocess` 解码异常）⇒ 工作树一度带 `MUTATION-M1` ⇒ 已改 `try/finally` 必还原，并重申提交前必查 `MUTATION-` 残留。**提交 `9c03b05`（前置清理）+ `0cf0f03`（P4 删除）；未 push。P5（归档 + CHANGELOG + AGENTS 治理表）待业主指示。** |
| **r15** | 2026-12-12 | **P5 收口**（业主指示"请做 P5 收口"）。① **本计划移入 `docs/history/plans/`，内容冻结**（STATUS 改为"已收口归档 r15"）。② **`CHANGELOG.md` 新增 `[Unreleased]` 段**（版本号不动：本批不提升 `src/version.h`，版本口径由业主另行决定）。③ **`AGENTS.md` 治理文档表加一行**，并同步两处受影响的表述：`docs/plans/` 的清空说明（现再次为空）与代码地图的 `fceux11-mapper` 条目（mapper 0 之外，2/3/7/13 亦已全量迁入）。④ **引用路径同步**（归档后旧路径会悬空）：`src/mapper_latch_rust.h:20`、`tests/f11qa/boards/mapper_latch_golden_test.cpp` 的头注释与捕获模式写入串、`docs/tech/cartridge.md` 两处 ⇒ 全部改为 `docs/history/plans/…`；**源码仅改注释与捕获串，零逻辑改动**，已重建复验。⑤ ⚠️ **一处刻意不动**：`tests/fixtures/golden_mapper_latch_fingerprint.json` 的 `_comment` 里仍写着旧路径 `docs/plans/…` —— 它是**冻结基线**，且 `_comment` **不参与任何比对**（测试只在捕获模式写它），改动基线文件会破坏"金标零改动"的纪律 ⇒ **登记不改**；新捕获的候选文件会写新路径。⑥ **未 push / 未 tag / 未改版本号**。 |






> ⚠️ 本计划坐标以 `main` @ `0cf0f03` 为准（r14，P4 删除提交）；**过期以源码为准**。
> **本文件已于 2026-12-12（r15）移入 `docs/history/plans/`，内容冻结不再续写。**
> **push / tag / 建分支**须业主另行明示。
