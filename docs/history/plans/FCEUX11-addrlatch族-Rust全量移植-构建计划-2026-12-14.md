# FCEUX11 — addrlatch 一族（23 板）Rust 全量移植 · 构建计划

> **STATUS: 已收口归档（2026-12-14 立项 r1 → 2026-12-17 r15 收口；内容冻结）** ——
> P0 ✅（r3）· P1 ✅（r6–r10，五维度）· P2 ✅（r11）· P3 ✅（r12，B/C 迁移 + legacy 提前删除）·
> P4 ✅（r14，G7/G10 守卫 + G8 扩例 + 门禁补洞 + 变异腿 L1–L10）· P5 ✅（r15，CHANGELOG/AGENTS/站点 12 语言页/
> 计划归档 + 版本 **v2.1.3**）。
> **终态实测**：`ctest -LE perf` **67/67** · mapper crate **131/0** · `unif_load_test` **54/0** ·
> `mapper_byte_diff` 175 案 169/6/0 · A1 名单 **62 → 48** · `addrlatch.cpp` 23 蹦床 + 23 注册 ·
> 许可证头 EXIT=0 · 金标/期望值零改动。**未 tag / 未 push / 未发版**（须业主另行明示）。
> ⚠️ 最初立项记录（留档）：2026-12-14 立项 r1 → r3 P0 完成；r5 2026-12-15 B2/B3 已解除、P1 前置门已开；
> r6 P1-a 完成（ABI rev 4）；r7 P1-b 完成；r8 P1-c 完成；r9 P1-d 完成；r10 P1-e 完成、
> **P1 框架扩展全部收口**；r11 P2 完成；r12 P3 完成；r13 本批更正与修复台账入档（§十一）；
> r14 2026-12-17 P4 完成（G7/G10 守卫 + G8 扩例 + 门禁补洞 + 变异腿 L1–L10）；r15 P5 收口。
> 业主已采纳下一组选型建议：**addrlatch 家族**（`src/boards/addrlatch.cpp`）。
> 本计划是它在框架化（`fceux11-mapper` P1–P4，已随 v2.1.2 收口）之后的
> **下一族迁移**：先补 5 个框架维度（P1），再整族清零（A 5 → B 14 → C 4 → 删 legacy）。
> **坐标口径**：`main` @ `76a3fcd`（v2.1.2 发版提交），2026-12-14 读码实测。
> **P0 执行/收口坐标**：`main` @ `784ce77`（plan r2）→ `b7dbf5f`（P0 收口 r3；源码树仍与 `76a3fcd` 相同，仅 `docs/plans/` 变更）。
> **前置成果**：mapper 0（v2.1.0）· datalatch 4 板（v2.1.1）· datalatch 26 板 + 框架化
> （v2.1.2）。两份已归档计划是范式来源：
> `docs/history/plans/FCEUX11-mapper-Rust移植框架化-构建计划-2026-12-12.md`（§十一 判据表
> 明确点名 addrlatch 及其四个前提）、`docs/history/plans/FCEUX11-datalatch族-Rust全量移植-构建计划-2026-12-08.md`。
> **业主裁决（2026-12-14）**：§2.7 的 **Q1–Q6 全部按推荐值通过**。P0 已收口（§四 P0 收口块 + §A.4）；
> **2026-12-15 r5**：业主选定「源码兼容补丁」，**B2/B3 已解除**（`f09b129`，本机构建 EXIT=0、`ctest -LE perf` 61/61、mapper crate 104/0）⇒ **P1 前置门已开**，下一步 P1-a。

---

## 〇、定位与范围

| 编号 | 目标 | 现状 |
|---|---|---|
| **G1** | **addrlatch 家族 23 板**（19 个 iNES 号 + 4 个 UNIF-only 板）的映射、16 位地址锁存、复位、读处理器、`dipswitch`、WRAM 全部由 Rust 持有 | 今天全在 `src/boards/addrlatch.cpp`（1 个 `Latch_Init` + 23 处调用） |
| **G2** | **框架扩展（前置）**：16 位 latch · Reset 相位 · 读 handler 表接线 · `dipswitch` 共享字节 · 新 op kind `15`（CHR-RAM 写保护开关） | 五个维度今天一条都没有（§1.6） |
| **G3** | **行为逐字节等价**（parity-first）：映射结果、读写窗口、`LATC`（2 字节）/`DIPSW`/`WRAM` 存档标签与顺序、电池、读 handler、复位 | 基线待 P0/P2/P3 冻结（§四） |
| **G4** | **整族清零**：23 板全部单一拓扑注册（A1 名单 62 → 48）→ 删除 `Latch_Init` / `LatchPower` / `LatchWrite` / `LatchReset` / `LatchClose` / `StateRestore` 与全部共享静态量 | 未开工 |

**成功长什么样**：
① `grep -c "Latch_Init(" src/boards/addrlatch.cpp` == **0**；11 个静态量零命中；
② 23 板全部走 Rust 桥接（`AddrLatchRustInit` 蹦床）且全部注册（19 iNES 号在
`MapperEntry` 注册表、4 个 UNIF-only 板在 `UnifMapperEntryRegister`）；
③ A 类 5 板既有 `golden_mapper/*.bin`（16 字节体）**逐字节不变**，
`mapper_byte_diff` 175 案、`mapper0`/`latch` 指纹、`mapper_load_test`、`unif_load_test` 全绿；
④ 新增 1 个 ctest 项（addrlatch 指纹）+ 1 条 op kind 15 执行器锁项；
⑤ 每条新能力（16 位截断 / reset / reset 覆盖 / 读 handler / dipswitch / WRAM /
CHR 写保护 / 状态体 / handler 安装）各有一条可红变异腿。

**明确排除**：

- **不改任何金标/期望值**：`tests/fixtures/golden_mapper/*.bin`、
  `tests/fixtures/golden_savestate_hashes.json`、`tests/tests.json`、既有两份冻结指纹 JSON。
  出现漂移一律视为**实现错**，不是"更新基线"。
- **不修 addrlatch 之外任何家族**：`datalatch.cpp`（已迁）· `addrlatch` 之外的文件零改动
  （`simple_carts.h` 中 5 个旧 Cart 类声明可随迁移清理，属本计划范围）。
- **不"按 NESdev 规范修正"任何行为** —— 见 §0.1。
- **不动 MMC1 / MMC3 / MMC5 / VRC* / N106 / Sachen 等**（§八 登记后续顺序）。
- 不做性能优化、不改版本号、不动 F11QA 期望值文件。
- **push / tag / 建分支 / 发版**：须业主另行明示。

### 0.1 parity-first（不可协商的底线）

本家族有多处"看起来像 bug"的 legacy 行为，**一律逐字复刻**、只登记不改：

- `LatchWrite` 写的是 **地址 A**（`latche = A`），**不是数据 V**；`latche` 是 **uint16**。
- `M92Sync` 用 **16 位**比较 `latche >= 0x9000`（截成 8 位就全错）。
- `BMCD1038Reset` 只做 `dipswitch++ & 3`，**不重置 latche、不调 `WSync`**；
  `UNL43272Reset` 把 `latche = 0` 再 sync（**忽略 `latcheinit = 0x0081`**）。
- `UNL43272_Init` 注册了 `AddExState(&dipswitch, 1, 0, "DIPSW")`，但该板读/复位都不读 `dipswitch`——照抄。
- `M227Sync` 用 `!hasBattery && (latche & 0x80) == 0x80` 决定 CHR-RAM 写保护（关闭写）；每次 sync 都调 `SetupCartCHRMapping`。
- 无 WRAM 时 `defread` 默认是 **`CartBROB`（开放总线读）**，不是 `CartBR`。
- 全部 23 板的写窗口都是 `0x8000-0xFFFF`；读窗口恒为 `0x6000-0xFFFF`（有 WRAM 时 `CartBR`，否则 `defread`）。

唯一例外：已证实的、会实际破坏运行的缺陷 —— 本批目前**没有**发现；若 P2/P3 发现，单独裁决、单独提交。

---

## 一、事实底座（全部实测，2026-12-14）

### 1.1 家族规模与形态分类

`src/boards/addrlatch.cpp` 约 565 行：**1 个 `Latch_Init`（`:65-89`）+ 23 处调用**（注意：框架计划
§1.3 写的「24 处调用」是 `Latch_Init(` 字符串命中数口径 = 1 定义 + 23 调用；**调用数是 23**）。
23 个 Init 中 19 个有 iNES 号、4 个是 UNIF-only：

| 类别 | 数量 | 号 / 名称 | 现状 |
|---|---|---|---|
| **A 类**（已注册、有 Cart、有金标、在 175 案） | **5** | 58 BMCGK192 · 59 · 60 BMCD1038 · 61 · 92 | `MapperEntryRegister` 落在 `addrlatch.cpp:540-563`；`golden_mapper/mapper58.bin` 等 5 个存在（体长 16，内容 `[mapper,0,0,0]`）；`mapper_byte_diff` 5 个用例 |
| **B 类**（A1 名单内、未注册、无 Cart、状态体为空） | **14** | 174 · 200 · 201 · 202 · 204 · 212 · 213 · 214 · 217 · 227 · 229 · 231 · 242 · 261 | 全部在 `tests/f11qa/boards/mapper_load_test.cpp:286-293` 的 `kUnregisteredBoardPowerMappers`（62 号名单）内 |
| **C 类**（UNIF-only，无 iNES 号） | **4** | `190in1` · `43272` · `G-146` · `NTD-03` | 只在 `src/unif_bmap.h`；`find_mapper_by_init` 查无注册（`UnifMapperEntryRegister` 通道已有，当前只有 A65AS/11160 使用） |

- 全部 23 板的写窗口 = `0x8000-0xFFFF`（23 处调用传 `0x8000, 0xFFFF`，**唯一一种**，比 datalatch 的 9 种简单）。
- 全部 23 板 `busc` 概念不存在（`LatchWrite` 不读总线）。
- 全部 23 板 `wram` 参数只有两个为 1：**227、242**（8192 字节，`SetupCartPRGMapping(0x10, ...)`）。
- 分母提醒：iNES board 条目 **221**、已迁 **29** 号（约 13%）；本族完成后 **48** 号（约 22%）。

### 1.2 共享机制逐行（`src/boards/addrlatch.cpp`）

共享静态量（`:24-32`）：`uint16 latche, latcheinit, addrreg0, addrreg1` · `uint8 dipswitch` ·
`void (*WSync)(void)` · `readfunc defread` · `uint8 *WRAM` · `FceuMallocPtr WRAM_owner` ·
`uint32 WRAMSIZE` · `uint8 hasBattery`（仅 `Mapper227_Init` 写，仅 `M227Sync` 读）。

| 函数 | 坐标 | 行为（逐条） |
|---|---|---|
| `LatchWrite(A,V)` | `:34-37` | `latche = A; WSync();` —— **写地址 A**，忽略 V |
| `LatchReset()` | `:39-42` | `latche = latcheinit; WSync();` |
| `LatchPower()` | `:44-54` | `latche = latcheinit; WSync();` → 有 WRAM：`SetReadHandler(0x6000,0xFFFF,CartBR)` · `SetWriteHandler(0x6000,0x7FFF,CartBW)` · `FCEU_CheatAddRAM(WRAMSIZE>>10, 0x6000, WRAM)`；否则 `SetReadHandler(0x6000,0xFFFF,defread)` → 最后 `SetWriteHandler(addrreg0,addrreg1,LatchWrite)`（后装覆盖前装） |
| `LatchClose()` | `:56-59` | `WRAM_owner.reset(); WRAM=nullptr;`（释放 WRAM） |
| `StateRestore(v)` | `:61-63` | `WSync();`（不重置 latche） |
| `Latch_Init(...)` | `:65-89` | 存 `latcheinit/addrreg0/1/WSync`；`defread = func ? func : CartBROB`；`info->Power=LatchPower; info->Reset=LatchReset; info->Close=LatchClose;`；与 datalatch 不同，**没有 NES 2.0 强制 WRAM 分支**；`if (wram) { WRAMSIZE=8192; allocate; SetupCartPRGMapping(0x10, WRAM, 8192, 1); if (battery) addSaveGameBuf; AddExState(WRAM, 8192, 0, "WRAM"); }`；`GameStateRestore = StateRestore; AddExState(&latche, 2, 0, "LATC");` |

**存档标签顺序**（逐字复刻）：`WRAM`（若有）→ `LATC`（2 字节，全部板）→ `DIPSW`（**仅 60 与 UNL43272**，
由各自 Init 在 `Latch_Init` 之后追加；`UNL43272` 虽然从不读它）。

**复位覆盖**（只有两块板，行为不同）：

| board | Reset 覆盖 | 坐标 | 行为 |
|---|---|---|---|
| 60 BMCD1038 | `BMCD1038Reset` | `:110-113` | `dipswitch = (dipswitch + 1) & 3;`（**不重置 latche、不 sync**） |
| `43272` | `UNL43272Reset` | `:139-142` | `latche = 0; WSync();`（忽略 `latcheinit`） |
| 其余 21 板 | 默认 `LatchReset` | `:39-42` | `latche = latcheinit; WSync();` |

**读处理器**（无 WRAM 时安装到 `$6000-$FFFF`；有 WRAM 时换成 `CartBR`）：

| board | handler | 坐标 | 行为 |
|---|---|---|---|
| 默认（19 板） | `CartBROB` | `cart.cpp:113-120` | 开放总线读（未映射页返回 DB） |
| 60 BMCD1038 | `BMCD1038Read` | `:103-108` | `(latche & 0x100) ? dipswitch : CartBR(A)` |
| `43272` | `UNL43272Read` | `:132-137` | `(latche & 0x400) ? CartBR(A & 0xFE) : CartBR(A)` |
| 59 | `M59Read` | `:174-179` | `(latche & 0x100) ? 0 : CartBR(A)` |
| 212 | `M212Read` | `:301-306` | `ret = CartBROB(A); if ((A & 0x0E010) == 0x6000) ret |= 0x80; return ret;` |

### 1.3 逐板维度表（Init / sync / init 值 / 类别）

（详细 sync 动作见 §十 附录 A。所有 `latcheinit` 都是 16 位值。）

| # | 号 | 名称（bmap） | Init | sync | `latcheinit` | read | reset | wram | 类 | golden |
|---|---|---|---|---|---|---|---|---|---|---|
| 1 | 60 | SIMBPLE BMC PIRATE C | `BMCD1038_Init` | `BMCD1038Sync` | `0x0000` | `BMCD1038Read` | `BMCD1038Reset` | 0 | A | mapper60 |
| 2 | — | UNIF `43272` | `UNL43272_Init` | `UNL43272Sync` | `0x0081` | `UNL43272Read` | `UNL43272Reset` | 0 | C | 无 |
| 3 | 58 | SIMBPLE BMC PIRATE B | `BMCGK192_Init` | `BMCGK192Sync` | `0x0000` | 默认 | 默认 | 0 | A | mapper58 |
| 4 | 59 | （空） | `Mapper59_Init` | `M59Sync` | `0x0000` | `M59Read` | 默认 | 0 | A | mapper59 |
| 5 | 61 | 20-in-1 KAISER Rev. A | `Mapper61_Init` | `M61Sync` | `0x0000` | 默认 | 默认 | 0 | A | mapper61 |
| 6 | 92 | JALECO JF-19 | `Mapper92_Init` | `M92Sync` | **`0x80B0`** | 默认 | 默认 | 0 | A | mapper92 |
| 7 | 174 | NTDec 5-in-1 | `Mapper174_Init` | `M174Sync` | `0x0000` | 默认 | 默认 | 0 | B | 无 |
| 8 | 200 | （空） | `Mapper200_Init` | `M200Sync` | **`0xFFFF`** | 默认 | 默认 | 0 | B | 无 |
| 9 | 201 | （空） | `Mapper201_Init` | `M201Sync` | **`0xFFFF`** | 默认 | 默认 | 0 | B | 无 |
| 10 | 202 | （空） | `Mapper202_Init` | `M202Sync` | `0x0000` | 默认 | 默认 | 0 | B | 无 |
| 11 | 204 | （空） | `Mapper204_Init` | `M204Sync` | **`0xFFFF`** | 默认 | 默认 | 0 | B | 无 |
| 12 | 212 | （空） | `Mapper212_Init` | `M212Sync` | `0x0000` | `M212Read` | 默认 | 0 | B | 无 |
| 13 | 213 | （空） | `Mapper213_Init` | `M213Sync` | `0x0000` | 默认 | 默认 | 0 | B | 无 |
| 14 | 214 | （空） | `Mapper214_Init` | `M214Sync` | `0x0000` | 默认 | 默认 | 0 | B | 无 |
| 15 | 217 | Redefined Discrete BMC | `Mapper217_Init` | `M217Sync` | `0x0000` | 默认 | 默认 | 0 | B | 无 |
| 16 | 227 | （空） | `Mapper227_Init` | `M227Sync` | `0x0000` | 默认 | 默认 | **1** | B | 无 |
| 17 | 229 | （空） | `Mapper229_Init` | `M229Sync` | `0x0000` | 默认 | 默认 | 0 | B | 无 |
| 18 | 231 | （空） | `Mapper231_Init` | `M231Sync` | `0x0000` | 默认 | 默认 | 0 | B | 无 |
| 19 | 242 | （空） | `Mapper242_Init` | `M242Sync` | `0x0000` | 默认 | 默认 | **1** | B | 无 |
| 20 | — | UNIF `190in1` | `BMC190in1_Init` | `BMC190in1Sync` | `0x0000` | 默认 | 默认 | 0 | C | 无 |
| 21 | 261 | 810544-CA-1 | `BMC810544CA1_Init` | `BMC810544CA1Sync` | `0x0000` | 默认 | 默认 | 0 | B | 无 |
| 22 | — | UNIF `NTD-03` | `BMCNTD03_Init` | `BMCNTD03Sync` | `0x0000` | 默认 | 默认 | 0 | C | 无 |
| 23 | — | UNIF `G-146` | `BMCG146_Init` | `BMCG146Sync` | `0x0000` | 默认 | 默认 | 0 | C | 无 |

注：`58/60/261` 同时有 UNIF 别名（`GK-192` / `D1038` / `810544-C-A1`），与 datalatch 的板一样
**同一 Init 符号**应能被两条 loader 路径解析；迁移后经 `find_mapper_by_init` 走 Rust。

**特殊单板行为（P0 必须逐条断言）**：

- **227**：`M227_Init` 在 `Latch_Init` 之后 `hasBattery = info->battery;`；`M227Sync` 顶部按
  `!hasBattery && (latche & 0x80) == 0x80` 调 `SetupCartCHRMapping(0, g_bus.chr_ptr()[0], 0x2000, 0|1)`
  （**每次 sync 都调**，且在其他映射 op 之前），`p = ((latche >> 2) & 0x1F) + ((latche & 0x100) >> 3)`、
  `L = (latche >> 9) & 1`（需要 ≥ 10 位 latch）。
- **92**：`uint8 reg = latche & 0xF0;` 但 `if (latche >= 0x9000)` 是 **16 位**判断；`latche & 15`。
- **G-146**：`if (latche & 0x800)` 是 UNROM 模式（需要 12 位）；`latche & ((latche & 0x40) >> 6)` 是 C++ 的
  `bool` 转整数再与（得到 0 或 1）。
- **NTD-03**：`prg = ((latche >> 10) & 0x1e)`、`chr = ((latche & 0x0300) >> 5) | (latche & 7)`（需要 14 位）。
- **212 的读 handler**：条件是 `(A & 0xE010) == 0x6000`，非 `A & 0xE000`。
- **`UNL43272Sync` 的 `FCEU_printf("unrecognized command %04x!\n", latche)`**：Rust 不变式禁止回调 C++，
  这是唯一无法逐字复刻的**日志**行为（不影响状态）——见 §2.7 Q4。

### 1.4 状态体与 Close

- **A 类 5 板的既有金标状态体 = 16 字节 `MapperStrategyA` 默认体**（已实测 `mapper58/59/60/61/92.bin`：
  `body_size=16`，内容 `[mapper, 0, 0, 0]`；5 个 Cart 类都是 `MapperStrategyA` 的无 override 子类）。
  迁移必须逐字节复刻（`state.rs::encode_snapshot` 可直接复用）。
- **B 类 14 板今天无 Cart**：`Cart::save_mapper_state()` 默认返回空体（`cart_class.cpp:259-261`），
  状态体只被 175 案 harness 消费、**不进存档**（框架计划 §2.8 第 5 条已核实）。
- **`"LATC"` 是 2 字节**（`uint16`，主机序 LE），**不是** datalatch 的 1 字节；
  `"DIPSW"` 1 字节只在 60 与 UNL43272 注册；`"WRAM"` 8192 字节只在 227/242。
- **Close**：`LatchClose` 释放 WRAM。A 类 5 板已注册 → `info->Close` 被 `CartInfo_CloseForward`
  顶掉 → 它们的 `LatchClose` 今天已经**不运行**（同 datalatch 登记项）；B/C 类未注册 → Close 是板级指针。
  迁移后全部单一拓扑，WRAM 改为 Rust context 持有、**下一次 init 释放**（同 datalatch P3
  语义变化 #1，非字节可见）——见 §2.7 Q6。

### 1.5 框架差距清单（五个维度 + 一个 op kind）

| # | 差距 | 需要的扩展 | 影响面 |
|---|---|---|---|
| **D1** | latch 是 **uint16**，写的是 **地址 A** | Rust 核心持有 `Box<u16>`；`MapperInit` 暴露 `latche_ptr` + **宽度（2 字节）**；C++ `AddExState(..., 2, 0, "LATC")`；`write(addr,val,bus)` 用 `addr & 0xFFFF` | `MapperInit` 布局变 → `ABI_REVISION` 3→4 + 头锁 |
| **D2** | 有 **Reset 相位**（含 2 个覆盖） | 新 FFI `fceux11_mapper_reset(ctx, plan)`；Rust `reset()` 按 profile 产生 plan；C++ 桥设 `info->Reset` thunk（`MapperStrategyA` 会捕获它转发） | 新符号 = ABI 变；NROM/latch 取空 plan（惰性） |
| **D3** | **自定义读 handler**（4 个 + 默认 `CartBROB`） | 执行器 `Env.reads`/`n_reads` 已存在但未用；补 handler id + 生成头常量 + 家族读 handler 表；C++ 读函数读共享 latche/dipswitch | 现有 `INSTALL_READ` 语义不变（aux=0 仍是 CartBR） |
| **D4** | **`dipswitch` 共享 1 字节** + `"DIPSW"` ex-state | `MapperInit` 增 `dipswitch_ptr`（没有 dipswitch 的板为 null）；Rust context 持有 `Box<u8>`；C++ 按板注册 `AddExState` | 同 D1 的布局变化 |
| **D5** | `M227Sync` 的 **`SetupCartCHRMapping`** | **新 op kind 15**（如 `SetChrMappingWritable`：`aux=chip, a=size, b=writable`，执行器 `SetupCartCHRMapping(aux, g_bus.chr_ptr()[aux], a, b)`） | 跨家族 op 表契约（§2.7 Q2） |

（`hasBattery` 不需要新维度：`MapperSpec.battery` 已携带，按每个 cart 的 `info->battery` 填即可；
`wram` 也不需要 `ines2` 规则——addrlatch 的 `Latch_Init` 没有 datalatch 的 NES 2.0 强制分支。）

### 1.6 现有门禁资产与盲区

- **资产**：
  - A 类 5 板的 `golden_mapper/*.bin`（16 字节体）+ `mapper_byte_diff` 5 个用例（`mapper58/59/60/61/92`）；
  - `mapper_load_test` 的 A1-S1/S2 sweep 已覆盖 14 个 B 类号（并断言它们**未注册**——迁移必须同步移出）；
  - `unif_load_test`（26 条）覆盖 UNIF 装载路径；`golden_common.h`（ROM 合成/探针/捕获公共头）；
  - `tests/f11qa/boards/mapper_init_failure_test.cpp`（失败语义探针）；两份既有指纹 JSON。
- **盲区**（本批必须自己补）：
  - addrlatch 没有任何指纹/夹具 harness；18 个 B/C 板既无金标、也不在 175 案；
  - C++ 版 golden 生成器已删（`tests/core/mapper_byte_diff_test.cpp` 不在仓里），
    Rust harness 是 **verify-only**（拒绝 `--generate`）⇒ 抓新锚需要**在删 legacy 之前**
    做一次临时捕获（§2.7 Q5）；
  - `mapper_init_failure_test` 只测 mapper 0 / latch 板；sentinel board code（300/301）也超过
    `test_inject_init_failure` 的 `< 256` 索引范围（C 类探针不可用，按现状登记）。

### 1.7 门禁基线（v2.1.2 收口归档读数；本机实测见 §A.4）

> 本机 mapper crate 已实测 **104/0**；`ctest -LE perf` 清单 61 项与归档一致，但**本机全量复跑
> 被 VS 2026 兼容阻塞（B2/B3，§四 P0 收口 #4）**，故下表 ctest 运行读数为 v2.1.2 归档值。

| 门禁 | 读数 |
|---|---|
| `ctest -LE perf` | **61/61** |
| `mapper0_golden_test` | **64 / 0** |
| `mapper_latch_golden_test` | **40 用例 / 615 断言 / 0 失败** |
| `mapper_byte_diff` | **175 案：169 pass / 6 skip / 0 fail** |
| `mapper_load_test` | **10 / 10**（A1 名单 62 号） |
| `unif_load_test` | **26 / 0** |
| `cargo test -p fceux11-mapper --lib` | **104 / 0** |
| 许可证头 `python scripts/license_headers/check.py` | EXIT=0 |

### 1.8 op 需求表与容量

| 引擎调用 | op kind | 本族使用 |
|---|---|---|
| `setprg8` | 1 | 未用 |
| `setprg8r` | 2 | 227 / 242（仅 WRAM chip `0x10`） |
| `setprg16` | 3 | 多数板 |
| `setprg32` | 4 | 多数板 |
| `setchr1` / `setchr4` | 5 / 6 | 未用 |
| `setchr8` | 7 | 多数板 |
| `setmirror` | 8 | 多数板 |
| `setmirrorw` / `setntamem` | 9 / 10 | 未用（执行器仍拒绝） |
| `InstallRead` | 11 | power 期（1 条） |
| `InstallWrite` | 12 | power 期 latch 窗口（1 条）+ WRAM 写窗口（227/242 各 1 条） |
| `CheatRam` | 13 | 227 / 242 |
| `setchr8r` | 14 | 未用 |
| **`SetupCartCHRMapping`** | **15（新）** | **仅 227** |

**单 plan 最大 op 数**：227 的 power = sync 6 op（CHR 开关 1 + PRG ≤2 + mirror 1 + chr8 1 + prg8r 1）
+ 4 op（读/写/CheatRam/latch 窗口）= **10 ≤ `MAX_PLAN_OPS=16`**，余量 6；其余板 ≤ 8。

---

## 二、架构裁决

### 2.1 单一拓扑（沿用框架 P3 口径）

- **23 板全部注册**：A 类 5 板保留 `MapperEntry`（factory 换成新的 `RustAddrLatchCart`）；
  B 类 14 板新增 `MapperEntry`；C 类 4 板走 `UnifMapperEntryRegister`（独立列表，`find_mapper(≥256)`
  仍返回 null）。
- **A1 名单 62 → 48**：从 `kUnregisteredBoardPowerMappers` 移出
  `174, 200, 201, 202, 204, 212, 213, 214, 217, 227, 229, 231, 242, 261`（14 个）；
  `mapper_load_test` 的 S1（分类完备）与 S2（条件断言）随代码同提交同步（同 datalatch R9 处置）。
- 注册带来的语义变化（显式记录）：Close 不再立即释放 WRAM（改为下次 init 释放，非字节可见）；
  B 类 14 板首次获得状态体（16 字节 `MapperStrategyA` 默认体，仅 175 案/harness 可见）；
  `Reset` 走 `MapperStrategyA` 捕获的 thunk 转发（`MapperStrategyA` 已排除 forwarder，无递归）。

### 2.2 Rust 侧模块结构（建议）

```
src/rust/crates/fceux11-mapper/src/boards/addrlatch/
  mod.rs        AddrLatch 状态机（唯一共享核心）：
                spec / latche: Box<u16> / dipswitch: Box<u8> / wram: Option<Box<[u8; 8192]>>
                begin()（空 plan——无 NES2 分支）
                power() → sync + 读/写窗口 + CheatRam + latch 写窗口
                write(addr, val, _bus, plan) → latche = addr as u16; sync
                reset(plan) → profile 的 reset 行为
                resync(plan) → sync（不重置 latche）
                snapshot(dst) → 16 字节 StrategyA 默认体
  profiles.rs   23 行 profile：code / mapper_number / latch_init: u16 / default_wram /
                read: ReadKind / reset: ResetKind / sync: fn(&AddrLatch, u16, &mut Plan)
```

- `ReadKind`：`OpenBus`（`CartBROB`）/ `Bmcd1038` / `Unl43272` / `M59` / `M212`。
- `ResetKind`：`LatchDefault`（`latche = init; sync`）/ `Bmcd1038Dip`（`dipswitch=(dip+1)&3`，无 sync）/
  `Unl43272Zero`（`latche = 0; sync`）。
- board 解析：`ffi.rs` 的 `create` 里按 `spec.board` 分派到 `nrom` / `latch` / `addrlatch`
  （建议把「board→家族」解析收敛成一个函数；未知 code 仍 `BadSpec = -2`）。
- **op 级期望表**（G11 式）：23 板 × (power / 若干代表性写 / reset / 读 handler 选择) 的期望
  **手抄自 legacy `addrlatch.cpp`**，写在 Rust 单测里；这是「迁对了」的唯一独立锚。

### 2.3 ABI 变更（D1/D4 的落点）

- `MapperSpec`：**输入字段已够**（board / mapper_number / mirror / battery / ines2 / submapper /
  wram_size_hdr / bat_wram_hdr），**计划不改布局**（仍 32 B）；若实现发现需要新输入（如 A/B 类
  区分），需另行裁决并改 32 B 锁。
- `MapperInit`：新增 `dipswitch_ptr: *mut u8`（无 dipswitch 板为 null）与 `latche_len: u32`
  （latch 家族 1，addrlatch 家族 2；C++ 用它决定 `AddExState(..., len, ...)`）；
  **布局锁从 40 字节更新为新尺寸**（按字段排布重算并在 Rust 锁测试 + C++ 侧加 `static_assert`）。
- `ABI_REVISION`：**3 → 4**（签名/布局变）；generated header 重新生成；
  `src/rust/build.rs` 常量块追加新常量（handler id、op kind 15）。
- 新 FFI 符号：`fceux11_mapper_reset(ctx, plan) -> i32`（8 → 9 个符号）。
- NROM / datalatch 的 `reset` 行为：**空 plan**（与 `begin`/`resync` 对 NROM 的处理一致，不重放 power）。

### 2.4 Reset 相位（D2）

- Rust：`AddrLatch::reset(&mut self, plan)`：
  - `LatchDefault`：`*latche = latch_init; sync(...)`
  - `Bmcd1038Dip`：`*dipswitch = (*dipswitch + 1) & 3;` → 空 plan（逐字对齐 `BMCD1038Reset`）
  - `Unl43272Zero`：`*latche = 0; sync(...)`
- C++：新桥在 init 末尾设 `info->Reset = AddrLatchRustReset`；`AddrLatchRustReset` 调
  `fceux11_mapper_reset` 并 `apply_plan`。注册后 loader 把 `info->Reset` 换成
  `CartInfo_ResetForward`；`MapperStrategyA` 构造时先捕获板级 thunk（非 forwarder）→
  `on_reset()` 转发到 thunk，与今天 A 类 5 板的行为一致。
- 存档恢复：`GameStateRestore = AddrLatchRustStateRestore` → `fceux11_mapper_resync`（不重置 latche）。

### 2.5 读 handler（D3）

- 执行器 `Env` 已有 `reads[]`/`n_reads` 与 `find_read`；`INSTALL_READ` 的 `aux==0` 继续是
  `CartBR`（datalatch 已依赖，不能改语义），其余查家族表。
- 新常量（生成头 + Rust 锁）：`HANDLER_CART_BROB` + 4 个 addrlatch 读 handler id，以及
  家族写 handler id（与 latch 的 `HANDLER_LATCH_WRITE=1` 各自表内独立编号即可；建议新号段
  避免歧义，具体号在 P1-c 定，零改动既有常量）。
- C++ 读函数（新桥 `mapper_addrlatch_rust.cpp`）读共享的 `*g_latche` 与 `*g_dipswitch`，
  逐字对齐 §1.2 表；`OpenBus` 直接用引擎的 `CartBROB`。
- 读窗口由 Rust `power()` 产出：有 WRAM → `InstallRead(0, 0x6000, 0xFFFF)`（CartBR）；
  无 WRAM → `InstallRead(read_id, 0x6000, 0xFFFF)`。

### 2.6 新 op kind 15（D5）

- 命名建议：**`SetChrMappingWritable = 15`**（`aux = chip`，`a = size`，`b = writable 0/1`）；
  执行器：`SetupCartCHRMapping(op.aux, fceu11::g_bus.chr_ptr()[op.aux], op.a, (int)op.b)`。
  只覆盖「用该 chip 当前缓冲重新 `SetupCartCHRMapping`」这一形态（够 M227 用；其它需要自定义
  CHRRAM 指针的板不在本批范围，op 文档写明限制）。
- 改动面（一次改齐，同 P3-0 前置 A 先例）：`plan.rs` 枚举 + 编号锁（1..=15 连续无洞）、
  `src/rust/build.rs` 常量块 +1、执行器 `case` + `static_assert`、生成头锁、
  新 ctest 项 `mapper_op_setchrmapping_test`（手工 plan 驱动执行器：chip/大小/writable 生效、
  未知 kind 仍硬错误）——**单独提交、单独评审**（跨家族契约，§2.7 Q2）。

### 2.7 裁决项（Q1–Q6；2026-12-14 业主全部按推荐值通过）

| 编号 | 问题 | 推荐 |
|---|---|---|
| **Q1** | **B/C 类状态体口径**：14+4 板今天无 Cart（空体）；注册后给什么体？ | **统一 16 字节 `MapperStrategyA` 默认体**（`[mapper, mirror_raw, wram_size, battery_wram_size]`，实证 A 类金标就是 `[mapper,0,0,0]`）；B/C 无既有金标，仅 175 案 harness 可见，不改用户存档；A 类 5 板逐字保持既有 16 字节体 |
| **Q2** | **op kind 15（`SetupCartCHRMapping`）**：扩容 vs 保留 M227 legacy | **扩容**（`SetChrMappingWritable = 15`），单独提交评审 + `mapper_op_setchrmapping_test` + 编号/余量锁；「保留 legacy」违背整族清零原则 |
| **Q3** | **C 类 4 个 UNIF-only 板的 board code** | 使用 registry sentinel 码 **302–305**（300/301 已属 A65AS/11160），经 `UnifMapperEntryRegister` 注册、不进按号寻址表；`find_mapper(≥256)` 仍 null |
| **Q4** | **`UNL43272Sync` 的 `FCEU_printf`**：Rust 不变式不允许回调 C++ | **不输出**（纯日志、不影响状态），在 CHANGELOG/计划登记为「唯一非状态差异」；若必须保留日志，另立 ABI 诊断通道（**不建议**在本批引入） |
| **Q5** | **B/C 类无既有金标的抓锚方式** | 在删 legacy **之前**（P4 前）允许一次**临时 legacy 捕获**（新增 capture 工具或临时恢复 C++ 生成模式），产出 B/C 的状态体金标/指纹 + 手抄 op 级表；随后删除临时工具。仅自捕获指纹不算合格（证据闸门） |
| **Q6** | **Close / WRAM 语义变化**：迁移后 `info->Close` 走 forwarder，`LatchClose` 不再运行 | **接受**（与 datalatch P3 语义变化 #1 一致：WRAM 由 Rust context 持有、下次 init 释放，非字节可见）；在 CHANGELOG 写明 |

> 外部信源交叉核对已做（§8.1）：四项发现均为**行为核对/登记**，不改变上表任何推荐
> —— 依据仍是 parity-first（legacy C++ 行为是唯一判据）+ 仓库不变式 + 业主「整族清零」原则。
>
> **裁决记录（2026-12-14）**：业主回复「Q1–Q6 按照建议」——**全部按上表推荐值通过**，P1 起可照此实施。

### 2.8 框架设计的工程合理性核查（实测）

| # | 核查项 | 结论 |
|---|---|---|
| 1 | 单一拓扑是否安全（注册后 Power/Reset 转发会不会递归） | ✅ `MapperStrategyA` 构造时显式排除 forwarder（`mapper_strategy_a.h:54-68`）；桥在 init 中设 `info->Power`/`info->Reset` thunk，loader 装 forwarder 之前已被捕获 |
| 2 | `Reset` 捕获是否可行 | ✅ `MapperStrategyA` 已捕获 `legacy_reset_` 并在 `on_reset()` 转发（`:73-75`）；当前 A 类 5 板就依赖这条路径 |
| 3 | op 容量 | ✅ 最大单 plan = 10 op（227 power），`MAX_PLAN_OPS = 16` 余量 6 |
| 4 | 读 handler 表是否要改执行器语义 | ❌ 不改：`Env.reads`/`n_reads`/`find_read` 与 `INSTALL_READ` 的 aux 分支已存在；只需新增常量与家族表 |
| 5 | `SetupCartCHRMapping` 能否由执行器统一做 | ✅ `executor` 已 include `boards/mapinc_bus.h`，可访问 `fceu11::g_bus.chr_ptr()`；M227 的调用形态固定为 `(0, chr_ptr[0], 0x2000, writable)` |
| 6 | 状态体是否安全 | ✅ 16 字节默认体与 5 个金标一致（实测 `[mapper,0,0,0]`）；B/C 补体仅 harness 可见（状态体不进存档） |
| 7 | 新 bridge 文件的 G2 守卫 | ⚠️ 现有 G2 锁只允许 **2** 个桥接文件调 C ABI（`crates/fceux11-mapper/src/lib.rs:154`）⇒ 新增 `src/mapper_addrlatch_rust.cpp` 必须**同提交**把 G2 名单扩为 3 个 |
| 8 | `unif_load_test` 对 C 类 | ✅ 前置 B（UNIF 装载器专项）已落地：`find_mapper_by_init` 扫两列表、按真实 Init 建 cart；C 类只需注册 + sentinel code |

---

## 三、目标架构

```
src/rust/crates/fceux11-mapper/
  plan.rs                         OpKind 1..=14（冻结） + 【新】15 SetChrMappingWritable
  core/mod.rs                     MapperSpec（32 B，不改）+ MapperSpec::addrlatch() 投影
  boards/addrlatch/mod.rs         AddrLatch 共享核心（16 位 latche / dipswitch / WRAM / 复位 / resync）
  boards/addrlatch/profiles.rs    23 行 profile + 23 个 sync（每板独立函数）
  state.rs                        encode_snapshot 复用（16 字节默认体）
  ffi.rs                          9 个符号（+ fceux11_mapper_reset）；Board 枚举 + 分派
  lib.rs                          G2 守卫更新（3 个 bridge）；新守卫
src/mapper_addrlatch_rust.{h,cpp} 【新】唯一 C ABI 调用点：init/power/write/reset/resync/close thunk
                                  + 自定义读 handler（4 个 + CartBROB）+ RustAddrLatchCart
src/mapper_rust_exec.{h,cpp}      + op 15 case + static_assert；Env.reads 首次投入使用
src/boards/addrlatch.cpp          23 个 Init 只剩 AddrLatchRustInit(info, code) 蹦床 + 注册
                                  （Latch_Init/LatchPower/Write/Reset/Close/StateRestore 与静态量删除）
tests/f11qa/boards/mapper_addrlatch_golden_test.cpp 【新】A 类金标 + B/C 行为指纹 + op 级表
```

**不变式**（承袭框架计划 §三）：Rust 不读总线、不回调 C++、不持函数指针；C++ 是唯一写 Bus 的地方；
bank 号→页表指针的掩码数学只有一份；**单一拓扑**（全部注册）。

---

## 四、阶段编排

> 出口判据写法沿用前两份计划：先写「允许的改动范围」，再写「必须为空的检查」。

### P0 · 清点与基线（不写业务）

1. 复核 §十 附录 A 的 23 行（板号 / Init / sync / `latcheinit` / read / reset / wram / 类别 /
   金标 / A1 名单归属），与源码逐行对照，产出 op 需求表（§1.8）。
2. 基线冻结：记录 `ctest -LE perf` 61/61、mapper crate 104/0、`mapper_byte_diff` 175 案、
   `mapper_load_test` 10/10、`unif_load_test` 26/0；记录 5 个既有金标文件 SHA256。
3. 确认 §1.5 的五个框架差距与 §2.7 六个裁决项已获业主裁决。
4. 不写业务代码；**不改 `src/`**。

**出口**：清点/基线入档（本计划 §一/§十 已给初稿，P0 复核后更新读数）；
`git diff` 只含 `docs/plans/`。

**收口（r3，2026-12-14）**：

1. **清点复核 ✅（与源码逐行对照，附录 A 无修正）**
   - `Latch_Init(` 命中 24 = 1 定义（`addrlatch.cpp:65-89`）+ **23 调用**；23 个写窗口全部
     `0x8000-0xFFFF`；`latcheinit` 非零仅 `43272=0x0081`、`92=0x80B0`、`200/201/204=0xFFFF`；
     `wram=1` 仅 227/242；静态量 11 个（`:24-32`）。
   - iNES 19 号与 `ines_bmap.h` 逐条一致（58/59/60/61/92/174/200/201/202/204/212/213/214/217/227/229/231/242/261）；
     UNIF-only 4 名（`190in1`/`43272`/`G-146`/`NTD-03`）+ 3 别名（`D1038`/`GK-192`/`810544-C-A1`）
     与 `unif_bmap.h` 一致。
   - `kUnregisteredBoardPowerMappers` 实测 **62** 号，14 个 B 类号**全部在列**。
   - 引擎调用面 grep：`setchr8`×24 · `setmirror`×19 · `setprg16`×47 · `setprg32`×17 · `setprg8r`×2 ·
     `SetupCartCHRMapping`×2（`:374/:376`，仅 227）· `FCEU_printf`×1（`:127`，仅 UNL43272）；
     无 `setprg8`/`setchr1`/`setchr4`/`setmirrorw`/`setntamem`/`setchr8r`/`setchr2` ⇒ §1.8 成立。
2. **裁决 ✅**：Q1–Q6 全部按推荐值通过（§2.7 裁决记录）。
3. **基线**：见 §A.4。`cargo test -p fceux11-mapper --lib` 本机实测 **104 / 0**；
   `ctest -N -LE perf` 本机清单 **Total Tests: 61**（与归档一致）；**本机全量构建被
   VS 2026 兼容问题阻塞（B2/B3）**，ctest 运行读数沿用 v2.1.2 归档（61/61 等）。
4. **环境发现（登记）**：
   - **B1（已解决）**：`src/rust/build.rs:192` 以**外部可执行文件**调用 `cbindgen`
     （`[build-dependencies]` 的库依赖不满足它）——缺 `cbindgen.exe` 时构建失败。
     已 `cargo install cbindgen --version 0.29.4`（与 `Cargo.lock` 一致）装到
     `%USERPROFILE%\.cargo\bin\cbindgen.exe`。仓库/CI 文档未列此前置。
   - **B2（未解决，待选择）**：MSVC 14.52（VS 2026）拒绝 `src/ppu_rendering.cpp:1430-1496` 的
     `bgdata`（`BGData::Record::Read` 内引用声明在类定义之后的全局实例）→ `error C2065`。
     临时验证：在 `:1415` 前加 `struct BGData; extern BGData bgdata;` 后该 TU 编译通过
     （**已还原，`src/` 当前零改动**）。CI 为 `windows-2022`（`f11qa.yml:83`，VS 2022），不受影响。
   - **B3（未解决，待选择）**：`src/utils/endian.h:28-59` 的 21 处 `int [[nodiscard]] …` 在
     MSVC 14.52 触发 `warning C5240`；在无 `/WX-` 的目标（如 `fceux11_headless_smoke_test`）
     被 `/WX` 提升为 `error C2220`。尚未动源码。
   - **建议下一步（二选一，待业主）**：(a) 打 2 处 VS 2026 兼容小补丁（B2 前向声明 + B3 属性位置，
     另立独立小项/提交，跨编译器合法）；(b) 安装 VS 2022 Build Tools
     （`Microsoft.VisualStudio.2022.BuildTools` 17.14.46，对齐 CI）。**选定前不进入 P1**
     （P1 需要本机编译与门禁实测）。
5. `git diff` 仅 `docs/plans/`（`src/` 零改动、金标零改动）。

### P1 · 框架扩展（前置，不迁板）

> **P1 前置门（P0 未闭项）**：本机 VS 2026 兼容阻塞 **B2/B3** 需先解决——二选一：
> (a) 打 2 处 VS 2026 兼容小补丁（B2 前向声明 + B3 `[[nodiscard]]` 位置；作为**独立小提交**、
> 跨 VS 2022/2026 合法、行为不变）；(b) 安装 VS 2022 Build Tools（对齐 CI `windows-2022`）。
> 选定前 **P1 不启动**（P1 的验收需要本机编译与 `ctest` 实测）。

按维度分提交（每项单独提交、单独评审；改动范围限于框架与生成头，**不动任何板文件**）：

- **P1-a（D1 + D4 的 ABI 部分）16 位 latch + `MapperInit` 扩展**：**一次性**新增
  `latche_len` + `dipswitch_ptr` 两个字段（§2.3）——布局只改一次、`ABI_REVISION` 3→4 只升一次；
  Rust 布局锁、C++ `static_assert`、生成头重生成；
  NROM/latch 既有行为不变（既有指纹逐字不变）。
- **P1-b（D2）Reset 相位**：`fceux11_mapper_reset`、NROM/latch 返回空 plan、Rust 单测 +
  C++ 桥接测试；既有测试不回归。
- **P1-c（D3）读 handler 接线**：新 handler id + 生成头常量 + 执行器/Env 表已有支持；
  新增「未知 handler id 仍硬错误」锁。
- **P1-d（D4 的语义部分）`dipswitch` 共享字节**：复用 P1-a 已暴露的 `dipswitch_ptr`；
  Rust context 持有 `Box<u8>` + reset/sync 读写语义 + Rust 单测；C++ 按板注册 `AddExState("DIPSW")`
  （**不再动 ABI 布局、不二次升 `ABI_REVISION`**）。
- **P1-e（D5）op kind 15**：`SetChrMappingWritable` 全链路（`plan.rs` · build.rs 常量块 ·
  执行器 case + `static_assert` · 编号锁扩到 15 · `MAX_PLAN_OPS` 余量复核）+
  ctest 项 `mapper_op_setchrmapping_test`（手工 plan 驱动，正向施加 + 未知 kind 硬错误）+ 变异腿。

**出口**：mapper crate 全绿、`ctest -LE perf` 项数增加且不回归、`src/boards/` 零改动、
两份既有指纹与 `golden_mapper/*.bin` 零改动、所有新维度各有可红变异腿。

### P2 · A 类 5 板迁移（试点，既有金标锚）

1. 新建 `boards/addrlatch/{mod.rs,profiles.rs}`（先 5 行 profile：58/59/60/61/92）、
   `ffi.rs` 分派与 `MapperSpec::addrlatch()`。
2. 新建 `src/mapper_addrlatch_rust.{h,cpp}` 桥接 + `RustAddrLatchCart : MapperStrategyA`；
   5 个 Init 改 `AddrLatchRustInit(info, code)`；5 个 `MapperEntry` factory 改
   `RustAddrLatchCart`（旧 `Mapper58/59/60/61/92Cart` 声明清理）。
3. **G2 守卫同步扩为 3 个 bridge 文件**（同提交）。
4. 新 ctest 项 `mapper_addrlatch_golden_test`（A 类 5 板：与既有 `golden_mapper/*.bin`
   16 字节体逐字节比对 + 指纹用例）。
5. 跑 op 级表（A 类 5 板部分，手抄自 legacy `addrlatch.cpp`）：power / 代表性写 / reset /
   读 handler（60 的 `0x100` 分支、59 的 `0x100` 分支）。

**允许的改动范围**：`crates/fceux11-mapper/src/{boards/addrlatch/*,ffi.rs,lib.rs}` ·
`src/mapper_addrlatch_rust.{h,cpp}` · `src/boards/addrlatch.cpp`（仅 5 个 Init 与注册）·
`src/boards/simple_carts.h`（5 个旧 Cart 类）· `tests/CMakeLists.txt` / 新 golden test。
**必须为空的检查**：`golden_mapper/*.bin` 差异为空；`datalatch.cpp` 零改动；
`mapper_byte_diff` 175 案读数不变（169/6/0）；A1 名单未动（仍 62）。

### P3 · B 类 14 + C 类 4 迁移（单一拓扑 + A1 收窄 + 捕获 legacy 锚）

1. **先抓锚（删 legacy 之前）**：按 Q5 批准的临时 capture 手段，为 B/C 18 板捕获
   **行为指纹**（power / 7 次 latch 写 / reset 的总线状态：PRG/CHR 页指针 + CHR-RAM 标志），
   落成 `tests/fixtures/golden_addrlatch_fingerprint.txt`；随后移除临时工具。
   ⚠️ **实际做法与本节初稿不同**（r13 订正）：**没有**为 B/C 板产出「状态体金标」——
   它们的 16 字节状态体是 `MapperStrategyA` 默认体（`[mapper,0,0,0]`），且 B 类板此前
   **未注册**，loader 直接拒绝它们 ⇒ 历史上从未产生过状态体可比对；真正的锚是行为指纹
   （覆盖 power/写/reset/读），由**永久测试**用 Rust 路径重放同一序列逐步比对（r12/r13）。
2. 14 个 B 类板改 `AddrLatchRustInit` + 新增 `MapperEntry`（factory `RustAddrLatchCart`）；
   从 `kUnregisteredBoardPowerMappers` 移出 14 个号（**62 → 48**）；
   `mapper_load_test` S1/S2 同步（S1 分类、S2 条件断言自动接受 registered）。
3. 4 个 C 类板入 Rust + `UnifMapperEntryRegister`（sentinel 302–305，Q3；
   `find_mapper(302..305)` 仍 null）。
4. 补全 23 板 op 级期望表（G11 式），覆盖所有真分支：M92 `latche >= 0x9000`、
   M61 位 4/5 XOR、M202/204 选择公式、M212 `0x4000`、M227 的 `latche & 0x80`/`0x100`/`0x200`
   与 `!hasBattery`、M229/231 分支、BMC810544CA1 `0x40`、NTD-03 `0x80`、G-146 `0x800`/`0x40`、
   BMCD1038 `0x80`/`0x100`、UNL43272 `0x81`/`0x400` 等。
   ⚠️ **实际覆盖面（r13 订正）**：**A 类 5 板**有逐板手抄的 op 级表（Rust 单测
   `every_board_emits_the_legacy_power_plan` 等）；**B/C 18 板没有逐板 op 表**，而是
   ①**legacy 行为指纹**（端到端更强：同一序列的总线状态逐步比对）+ ②**profile 常量锁**
   （init 值 / 读者 / reset 类型 / WRAM / 窗口，逐条对照 legacy `Latch_Init` 调用）。
5. 新 ROM 夹具（如需要）：按 `tests/fixtures/generate_test_roms.py` 同款合成最小 ROM，
   覆盖 B/C 号（金标/指纹用例用）。
   ⚠️ **实际做法（r13 订正）**：**没有新增 ROM 夹具**——B/C 板此前未注册，loader 走不到；
   指纹测试直接经桥接驱动板（`AddrLatchRustInit` + 写 handler + reset），不需要 ROM。

**允许的改动范围**：同 P2 + `tests/f11qa/boards/mapper_load_test.cpp`（A1 名单与 S1/S2）+
`src/unif_bmap.h` 如需（Init 符号不变则零改动）。
**必须为空的检查**：`golden_mapper/*.bin` 既有文件零改动；`unif_load_test` 不回归；
`mapper_load_test` S1/S2 全绿且名单 48；`find_mapper(302..305)` == null。

### P4 · 删除 legacy 机制 + 守卫 + 变异腿

1. **删除**：`Latch_Init` / `LatchPower` / `LatchWrite` / `LatchReset` / `LatchClose` /
   `StateRestore` 与全部静态量（`latche`, `latcheinit`, `addrreg0`, `addrreg1`, `dipswitch`,
   `WSync`, `defread`, `WRAM`, `WRAM_owner`, `WRAMSIZE`, `hasBattery`）；
   23 个 Init 全为 `AddrLatchRustInit` 蹦床；`addrlatch.cpp` 仅剩蹦床 + 注册。
   ✅ **已在 P3 完成（r12/r13 订正）**：迁完 23 板后 legacy 机制整体成为未引用代码，
   `/W4 /WX` 下 C4505 直接报错 ⇒ 编译器强制删除；**P4 因此只剩第 2、3 步**（守卫 + 变异腿）。
2. **守卫**（Rust 锁，与代码同提交）：
   - addrlatch 版 G6：`addrlatch.cpp` 内 `Latch_Init(` 与上述静态量零命中（按词边界判）；
   - addrlatch 版 G10：`src/` 下不得再定义任何已迁 addrlatch 的 `*Sync(` 或旧 Cart 类；
   - G2 已含第 3 个 bridge（P2 已落）。
3. **变异腿**（每条独立改 → 重建 → 跑 → 还原，读数入档）：
   - **L1** 16 位截断：M92 用 `latche as u8` 比较 `0x9000`（或 M227 丢 bit 8/9）⇒ 指纹/op 表红；
   - **L2** `latcheinit`：M92 `0x80B0`→`0xB0`（或 M200 `0xFFFF`→`0xFF`）⇒ 红；
   - **L3** reset 默认：`LatchDefault` 不重置 latche / 不 sync ⇒ 红；
   - **L4** reset 覆盖：`BMCD1038Reset` 改成重置 latche+sync（或去掉 `dipswitch++`）⇒ 红；
   - **L5** 读 handler：`OpenBus` 误装 `CartBR`；或 M212 去掉 `| 0x80`；或 M59 去掉分支 ⇒ 红；
   - **L6** `dipswitch`：ex-state 标签/长度改错或读 handler 返回常量 ⇒ 红；
   - **L7** WRAM 默认：227/242 `default_wram` true→false ⇒ 红；
   - **L8** CHR 写保护 op：M227 恒 `writable=1`（去掉分支）⇒ 红；
   - **L9** 状态体：mapper 字节/长度改错 ⇒ 红；
   - **L10** handler 安装顺序/窗口（latch 写窗口被 CartBW 覆盖或读窗口装错地址）⇒ 红。
4. 跑全部门禁（§五）。

**收口（r14，2026-12-17）**：

1. **守卫（G7/G10）✅**：Rust 新增 `the_legacy_addrlatch_mechanism_is_gone`（先去 C++ 注释，再断言
   `addrlatch.cpp` 无 `Latch_Init(`、11 个静态量词边界零命中、恰 23 个 `AddrLatchRustInit(info,`
   蹦床）；G10 名单扩入 23 个 addrlatch `*Sync` 与 5 个旧 `Mapper{58,59,60,61,92}Cart`
   （`no_migrated_board_keeps_a_cpp_sync_or_cart`）；G6 文档注释订正为「已由 G7 覆盖」。
2. **G8 ✅**：`mapper_init_failure_test` 增加 mapper 58（`fixtures/mapper_mapper58.nes`）注入用例。
3. **门禁补洞 ✅**：`unif_load_test` 增 4 个 addrlatch UNIF-only C 类（190in1 / 43272 / G-146 /
   NTD-03）经 `find_mapper_by_init` 可装载的断言（16 字节状态体含 sentinel 低/高字节、
   `find_mapper(302..305)==null`）与 43272 读 handler 行为（**发现并钉住 legacy 的
   `CartBR(A & 0xFE)` 字面量清高字节怪癖**，parity-first 照抄）；`mapper_addrlatch_golden_test`
   增 59 / 60 读 handler 行为（bit8 分支、dipswitch 随 reset 前进）；`mapper_addrlatch_fingerprint_test`
   增 212 读 handler 行为（`(A & 0xE010) == 0x6000` 强制 bit7，0x6010 不强制）；
   `mapper_addrlatch_probe.h` 删除 P3 后已死的 legacy `init_legacy()` 路径。
4. **parity 订正 ✅**：`AddrLatch::snapshot` 的 `mirror_raw` 由恒 `0` 改为 `spec.mirror` ——
   legacy `MapperStrategyA::save_mapper_state()` 读 `Cart::mirror_raw()`，而两个 loader 都在
   Init 后以 `CartInfo::mirror` 填充它（iNES 由 `ines.cpp`、UNIF 由 `unif.cpp`；原注释
   「`set_mirror` 只在 unif.cpp 调用」与源码不符）；`spec.wram_size_hdr` / `bat_wram_hdr`
   与 `Cart::wram_size_` 同源，保持不变。新增 Rust 锁
   `the_state_body_carries_mirror_and_wram_header_fields`；`core/mod.rs` 的 `MapperSpec::mirror`
   文档同步订正。
5. **陈旧清理 ✅**：`dipswitch.rs` / `ffi.rs` / `lib.rs` / 桥接文件中「P2/P3 会点亮」类过时注释；
   新增 `ffi::tests::create_reports_the_addrlatch_dipswitch`（60 / 303 非 null，58 / 92 / 305 null，
   同时钉住 I1 的板级优先修复）。
6. **变异腿 L1–L10 ✅（每条独立改 → `cargo test -p fceux11-mapper --lib` → 还原）**：
   L1 M92 截断 130/1（`mapper92_keeps_the_high_half_of_the_latch`）· L2 M92 init `0x80B0→0x00B0`
   130/1（`every_board_reports_the_legacy_constants`）· L3 LatchDefault 丢 re-sync 130/1 ·
   L4 BMCD1038 reset 不前进 dipswitch 130/1 · L5 OpenBus 误装 CartBR 130/1
   （`every_board_emits_the_legacy_power_plan`）· L6 mapper 60 无 dipswitch 127/4 ·
   L7 mapper 227 `default_wram` false 130/1（`every_bc_board_reports_the_legacy_constants`）·
   L8 mapper 227 CHR 写保护恒关 130/1（`mapper227_chr_write_protect_follows_battery_and_latch`）·
   L9 状态体 mapper 字节 +1 129/2 · L10 读窗口装到 0x8000 130/1；**还原后 131/0**。
   日志在 `build/p4_mut_L*.log`（gitignored）。
7. **终读数**：mapper crate **131/0**（127 + 4 条新锁）、`ctest -LE perf` **67/67**
   （`unif_load_test` 54/0）、许可证头 EXIT=0；金标 / 期望值 / 版本号零改动。
   ⚠️ 改动仍在工作树，未提交（待业主指示）。

**出口**：§〇 的五条「成功长什么样」全部成立；`ctest -LE perf` 全绿（项数不减少）。

### P5 · 收口

1. `CHANGELOG.md` `[Unreleased]` 增 addrlatch 段（含两处语义变化：Close/WRAM 释放时机、
   B 类 14 板状态体从空体变 16 字节；A1 名单 62→48；UNIF-only sentinel 302–305；Q4 日志差异）。
2. `AGENTS.md` 治理文档表加一行；门禁基线同步（mapper crate 计数、ctest 项数、A1 名单 48）。
3. 本计划移入 `docs/history/plans/`（内容冻结）。
4. **版本号不动**；push / tag / 发版须业主另行明示。

**收口（r15，2026-12-17）**：

1. **CHANGELOG ✅**：`[Unreleased]` 清空占位；新增 `[2.1.3] — 2026-12-17` 正式段（Changed / Added /
   Known limitations）——addrlatch 23 板 + 框架五项扩展 + ABI 修订 4 + 门禁清单 + 三处非字节可见语义
   （Close/WRAM 释放时机、14 个 B 类号首次注册与 16 B 状态体、UNIF 43272 诊断 printf 删除）+
   `CartBR(A & 0xFE)` legacy 怪癖登记。
2. **版本 v2.1.3 ✅（业主明示；覆盖原步骤 4 的「版本号不动」）**：`src/version.h` PATCH 2→3
   （NUMERIC **20103**；`FCEU_VERSION_STRING` / `FCEU_DISPLAY_VERSION` 两个硬编码串同步并加 v2.1.3
   历史注）· `CMakeLists.txt` `project(VERSION 2.1.3)` · `readme.md` 徽章 v2.1.3 ·
   站点 12 语言页（title/meta/og/twitter/JSON-LD/pill/whatsnew 区块）同步到 v2.1.3（新文案 4 条，
   `extract_release_notes.py --version 2.1.3 --check` 通过：4 entries / 12 locales / CHANGELOG 段在）。
3. **AGENTS.md ✅**：治理文档表新增本计划行；`docs/plans/` 清空说明更新；本地门禁按 `ctest -LE perf`
   **67 项**更新（列出 6 个新测试项）；mapper crate 门禁基线 **104 → 131** 并补数目链条。
4. **本计划移入 `docs/history/plans/`**（内容冻结）；**未 commit / 未 push / 未 tag**（须业主另行明示）。

---

## 五、门禁与验收总表

| 门禁 | 命令/对象 | 通过标准 |
|---|---|---|
| NES 侧 | `ctest --test-dir build -LE perf --output-on-failure` | 全绿，**项数不减少**（新增 `mapper_addrlatch_golden_test`、`mapper_op_setchrmapping_test`） |
| Rust 侧 | CI 同款 cargo（10 crate + GBA 隔离） | **0 failed**（ignored 沿既有基线，failed 不增） |
| mapper crate | `cargo test -p fceux11-mapper --lib` | 全绿；op 编号 1..=15、布局锁、G1/G2/G6/G10 扩展、23 板 op 级表 |
| 既有金标 | `git diff --exit-code tests/fixtures/golden_mapper/ tests/fixtures/golden_savestate_hashes.json tests/tests.json` | 差异为空（P2/P3 前先记录 SHA256） |
| 既有指纹 | `mapper0_golden_test`（64/0）· `mapper_latch_golden_test`（40/615/0） | 逐字不变 |
| byte-diff | `mapper_byte_diff`（175 案） | 读数不变（169 pass / 6 skip / 0 fail），A 类 5 案继续 pass |
| 注册/板级 Power | `mapper_load_test` | S1/S2 全绿；A1 名单 **62 → 48**（P3 后） |
| UNIF | `unif_load_test` | 全绿；C 类 4 板经 `UnifMapperEntryRegister` 可装载 |
| 生成头 | 直接查 `src/rust/fceux11_rust.h` | 新 op kind 15、新 handler id 常量可见（不靠构建日志） |
| 变异腿 | 每条独立跑 | 能红 + 还原后全绿 + 无 `MUTATION-` 残留 |
| 许可证头 | `python scripts/license_headers/check.py` | EXIT=0（新 `.cpp/.h` 须带 GPL 头） |

---

## 六、反向守卫（与代码同提交）

| 编号 | 守卫 | 形式 |
|---|---|---|
| **G1** | 执行器唯一（不变） | `only_one_cpp_file_defines_the_plan_executor` |
| **G2** | C ABI 调用点唯一，**扩为 3 个 bridge** | `only_the_two_bridges_call_the_mapper_c_abi` → 名单加 `src/mapper_addrlatch_rust.cpp`（P2 同提交） |
| **G3** | op kind 编号冻结 **1..=15** | Rust 单测逐值 + 1..=15 连续无洞 + C++ `static_assert` + 生成头常量 |
| **G4** | 常量进生成头（扩） | 头锁断言新 op/handler 常量；C++ 不再写字面量 |
| **G5** | 金标零改动 | `git diff --exit-code tests/fixtures/golden_mapper/ tests/fixtures/golden_savestate_hashes.json tests/tests.json` |
| **G6** | datalatch legacy 清零（不变） | 既有 Rust 守卫继续绿 |
| **G7** | **addrlatch legacy 清零**（P4） | `addrlatch.cpp` 内 `Latch_Init(` 与 11 个静态量零命中（词边界） |
| **G8** | 失败语义（不变 + 扩探针） | 共享 `init_failed` 标志；新桥失败必须置位；`mapper_init_failure_test` 增加一个 addrlatch iNES 板（如 58）的注入用例 |
| **G9** | 单一拓扑 | 23 板全部注册；`kUnregisteredBoardPowerMappers` 不再含 14 个 B 类号（62 → 48）；`find_mapper(302..305)` == null |
| **G10** | 不留 legacy 岛（P4） | `src/` 下不再定义已迁 addrlatch 的 `static void *Sync(` 或旧 `Mapper58/59/60/61/92Cart` 类 |
| **G11** | **映射决策有独立锚** | 23 板 × (power / 写 / reset / 读 handler) 的期望 op 表**手抄自 legacy `addrlatch.cpp`**；外加 legacy 捕获的状态体金标（Q5）。自捕获指纹单独不算 |
| **G12** | ABI 布局锁 | `MapperSpec` 32 B（若未改）；`MapperInit` 新尺寸；`PlanOp` 12 B / `Plan` 4+16×12；`ABI_REVISION == 4` |

---

## 七、风险与 kill criterion

| 编号 | 风险 | 缓解 | 触发即停的判据 |
|---|---|---|---|
| **R1** | 框架扩展（16 位 latch / ABI bump / reset / read 表 / op 15）回归既有家族 | 所有新相位对 NROM/latch 取空 plan；既有两份指纹与 175 案零漂移 | 既有金标/指纹出现任何无法解释的漂移 ⇒ 停 |
| **R2** | **latch 写的是地址 A 而非 V**；16 位截断/高位丢失 | op 级表覆盖 ≥9 位 latch 分支；L1/L2 变异腿 | 任一板的高位分支未被测试覆盖 ⇒ 停，补表 |
| **R3** | 把复位/读 handler 的怪癖"规范化"（BMCD1038Reset 不 sync；UNL43272Reset 忽略 init；默认 CartBROB） | §0.1 清单 + L3/L4/L5 变异腿；逐板对照 legacy 行 | 发现某板 parity 无法在不改 legacy 语义下复现 ⇒ 停并登记 |
| **R4** | op 表扩容被偷偷夹带 | P1-e 单独提交评审；G3/G4 + `mapper_op_setchrmapping_test` | 需要第 16 个 kind 才能继续 ⇒ 停并单独裁决 |
| **R5** | B/C 18 板无任何既有锚 ⇒ 「只自证」 | Q5 批准的 legacy 捕获 + G11 手抄表；删除 legacy 前完成 | 拿不到 legacy 锚（或只有自捕获）⇒ 不许删 legacy |
| **R6** | A1 门禁语义变更未评审（62→48） | `mapper_load_test` S1/S2 与代码同提交、单独说明 | 门禁被顺手改绿 ⇒ 停 |
| **R7** | 成本失控 / 范围膨胀（5 维度 + 23 板） | 按 P1-a..e 分提交；每项有独立验收 | P1 发现还需第 6 个框架维度（如时序/事件）⇒ 停，重新裁决范围 |
| **R8** | C 类 UNIF-only 不可测（sentinel 码 > 255，`test_inject_init_failure` 索引不到） | 登记其探针限制；靠 `unif_load_test` + op 级表覆盖 | 断言需要 sentinel 板失败注入 ⇒ 接受仅 iNES 号可注入，登记 |
| **R9** | 注册带来的语义变化被忽略 | 显式写进 CHANGELOG/§2.1（Close/WRAM、状态体、A1 名单） | 有人把注册当纯重构 ⇒ 停，补文档 |
| **R10** | G2 守卫未同提交扩展 ⇒ 新 bridge 直接红 | P2 第 3 步显式列为同提交项 | 出现「先红后修」的提交 ⇒ 停，改正 |
| **R11** | 本机工具链与 CI 不一致（VS 2026 / MSVC 14.52 vs CI `windows-2022` / VS 2022）：已实测暴露 **B2**（`ppu_rendering.cpp` C2065 `bgdata`）与 **B3**（`endian.h` C5240 → `/WX` 下 C2220） | 作为 **P1 前置门**二选一：兼容小补丁（独立提交、行为不变）或装 VS 2022 Build Tools；无论选哪条，CI 仍跑 VS 2022 兜底 | 本机无法完成构建 / `ctest -LE perf` 复跑 ⇒ **不进入 P1**；若兼容补丁出现任何行为/金标漂移 ⇒ 停 |

**总 kill criterion**：若 P1 的任一框架扩展无法在不改变既有家族行为的前提下落地，或 P2 的 5 个金标
出现任何漂移，**停止本计划**，把差异登记为独立缺陷，回到 P0 重新评估。
另：**B2/B3 未决期间不得启动 P1**（P1 前置门）。

---

## 八、登记项（本计划不做，但不许忘）

1. **后续家族顺序**（框架计划 §十一 判据表）：addrlatch 完成后再做「时序 / 事件 plan 语义」设计专项，
   然后 **MMC3 家族**（30 板，`mmc3.cpp` 1866 行（非空行 1612）+ `mmc3_base_cart` + variants）与 **MMC1**；
   MMC3 依赖 `GameHBIRQHook`/`mmc3_hb`（`g_cpu.scanline()` / `timestamp`）+ 165/118/119 的 `PPU_hook`；
   MMC1 依赖 `timestampbase + g_cpu.timestamp_ref()` 写防抖 + hooks + 105 的 IRQ。
   MMC2/4 依赖 `PPU_hook`；VRC*/N106 依赖 IRQ/扩展音频；Sachen 需 `setchr2` + `UNIFchrrama` + 开放总线读。
2. **一次性板（无共享机制）**：按 §十一「迁完删不掉任何共享代码」口径不迁。
3. `simple_carts.h` 中 5 个旧 `Mapper{58,59,60,61,92}Cart` 类、`addrlatch.cpp` 的注册块：随 P2/P4 清理
   （本计划范围内，但需保留 23 板注册的单一来源）。
4. `UNL43272` 的 `FCEU_printf` 日志差异（Q4）；`UNL43272_Init` 注册未用 `DIPSW` 的怪癖（照抄）。
5. `test_inject_init_failure` 对 `board >= 256`（UNIF-only sentinel）不可用（现状限制，登记）。
6. 既有测试缺口（承袭）：`bench_tolerance_test` advisory；`ctest` 本地门禁口径为 `-LE perf`。
7. **本机构建环境前置（B1–B3）**：`cbindgen.exe` 0.29.4 需预装（B1，已装；BuildGuide 未列，待补文档）；
   VS 2026 与 CI（`windows-2022` / VS 2022）不兼容的两处源码点 B2/B3 待业主选修复路径
   （**P1 前置门**；详见 §四 P0 收口 #4 与 §七 R11）。

### 8.1 外部信源交叉核对（2026-12-14；非约束性，parity-first 不变）

**可达性**：`www.nesdev.org` 直连 **HTTP 403**（Cloudflare，与 datalatch 计划 §8.1 一致）；
本次经 WebSearch 摘要取得四块板的文档要点（搜索摘要 ≠ 原文，P0 复核时如需引用应另找
可访问镜像或归档材料）。**以下均不改行为，只作为登记/交叉核对线索**：

1. **227**：NESdev 描述「多合一卡（无电池 / submapper 1）在 O=1（bit 7）时 CHR-RAM 写保护，
   O=0 时写使能；带电池变体（Waixing/Nanjing/Yancheng，FW-01）不实现 UNROM 式 bank 切换」；
   并指向上游 FCEUX 提交 `c4ce3ac`「Mapper 227: Fix CHR-RAM protect check」——
   与本仓 legacy `!hasBattery && (latche & 0x80) == 0x80` 逐字一致 ⇒ 印证 §0.1 的 parity 目标
   与 Q2 新 op 15 的必要性。**潜在外部偏差登记**：legacy 只判 `hasBattery`，未看 NES 2.0
   submapper（NESdev 把 submapper 1 也列为写保护档）——parity-first，只登记不改。
2. **92**：社区笔记称 FCEUX 的「地址总线锁存 + `latche >= 0x9000` + `0x80B0` init」是
   **FCEUX 特有**（Nestopia/Mesen 用数据位 7/6 的常规描述）⇒ 进一步坐实 §0.1 的
   「必须保留 16 位比较与地址锁存」；列为已知硬件偏差（登记，不按 NESdev 修正）。
3. **261（810544-C-A1）**：NESdev NES 2.0 Mapper 261 的位级公式与 legacy
   `BMC810544CA1Sync`（`bank=latche>>7`、bit6 选 32K/16K 模式、`bit5` 低 bank 位、
   `latche & 0x0f` CHR、`bit4` 镜像）一致 ⇒ 交叉核对通过；附录 A #21 无需改。
4. **UNL `43272` 与 iNES 242 的命名冲突**：NESdev 的 iNES Mapper 242 页把 UNIF MAPR 写作
   `UNL-43272`，但本仓 `Mapper242`（`M242Sync`：`setchr8(0); setprg8r(0x10,0x6000,0);
   setprg32(0x8000,(latche>>3)&0xf); setmirror(...)`）与 UNIF-only `43272`
   （`UNL43272Sync`：`(latche&0x81)==0x81` 才 `setprg32`；读 handler 掩 `A&0xFE`；reset=0）
   是**两块不同行为**的板。⇒ parity-first：两者都照 legacy 保留；P0 时在清点表注明此命名冲突，
   不合并、不改号，避免后续按外部文档"修复"。

---

## 九、变更记录

| r | 日期 | 内容 |
|---|---|---|
| **r15** | 2026-12-17 | **P5 收口 + 版本 v2.1.3**：CHANGELOG `[2.1.3] — 2026-12-17` 正式段（Changed/Added/Known limitations：addrlatch 23 板、框架五项扩展、ABI rev 4、语义变化、`0xFE` 怪癖登记）；`src/version.h` PATCH 2→3（NUMERIC **20103**，两个硬编码版本串同步）+ `CMakeLists.txt` 2.1.3 + readme 徽章；站点 12 语言页 title/meta/og/twitter/JSON-LD/pill/whatsnew 全部更新（`extract_release_notes --version 2.1.3 --check` OK：4 entries / 12 locales / CHANGELOG 段在）；`AGENTS.md` 治理表新增本计划行 + `docs/plans/` 说明 + 门禁基线（ctest 67 项、mapper crate 104→131）；本计划移入 `docs/history/plans/`（内容冻结）。终态：**mapper crate 131/0 · `ctest -LE perf` 67/67 · 许可证头 EXIT=0**。**未 commit / 未 push / 未 tag。** |
| **r14** | 2026-12-17 | **P4 完成（守卫 + 变异腿；legacy 删除已由 P3 完成）**：**G7** `the_legacy_addrlatch_mechanism_is_gone`（去注释扫 `addrlatch.cpp`：`Latch_Init(` 与 11 静态量零命中 + 23 个 `AddrLatchRustInit(info,` 蹦床）· **G10** 名单 +23 `*Sync` +5 旧 Cart 类 · **G8** `mapper_init_failure_test` 增 mapper 58 · **门禁补洞**：`unif_load_test` 增 4 个 addrlatch UNIF-only 板装载断言与 43272 读 handler（**钉住 legacy `CartBR(A & 0xFE)` 清高字节怪癖**）、`mapper_addrlatch_golden_test` 增 59/60 读 handler 行为、`mapper_addrlatch_fingerprint_test` 增 212 读 handler 行为（mask 0xE010）、probe 删死 legacy 路径 · **parity**：`AddrLatch::snapshot` mirror 由恒 0 → `spec.mirror`（legacy `Cart::mirror_raw()` 由两个 loader 从 `CartInfo::mirror` 填充；原注释与源码不符）+ 新锁 `the_state_body_carries_mirror_and_wram_header_fields` · **清理**：dipswitch/ffi/lib/桥接陈旧注释 + `ffi::create_reports_the_addrlatch_dipswitch` 锁（60/303 非 null） · **变异腿 L1–L10 全红还原**（130/1·130/1·130/1·130/1·130/1·127/4·130/1·130/1·129/2·130/1；还原 131/0）。终读数 **mapper crate 131/0 · `ctest -LE perf` 67/67 · 许可证头 EXIT=0**；金标/期望值/版本号零改动；改动未提交。 |
| **r1** | 2026-12-14 | 立项（业主已采纳下一组选型建议 = addrlatch 家族）。落本计划：事实底座（23 板 = A 5 / B 14 / C 4；全部写窗口 `0x8000-0xFFFF`；16 位 latch 且写地址 A；read 4 个自定义 + 默认 `CartBROB`；reset 2 个覆盖；dipswitch；227 的 `SetupCartCHRMapping`；A 类金标 16 字节 `[mapper,0,0,0]`；A1 62 含 14 个本族号）、五个框架差距（16 位 latch / Reset 相位 / 读 handler / dipswitch 共享字节 / op kind 15）、目标架构、P0–P5 阶段编排、门禁与守卫 G1–G12、风险 R1–R10、待裁决 Q1–Q6。**未写任何实现代码。** |
| **r2** | 2026-12-14 | 外部信源交叉核对（§8.1）。NESdev 直连 403（同前置）；经 WebSearch 摘要核对 227 / 92 / 261 / UNL 43272 与 iNES 242 命名冲突四条，全部为**行为核对与登记**：227 的 CHR 写保护与 legacy 一致（上游 FCEUX 提交 `c4ce3ac` 佐证；登记「legacy 未看 submapper」外部偏差）；92 坐实为 FCEUX 特有地址锁存实现；261 公式与 legacy 一致；iNES 242 与 UNL 43272 是两块不同行为的板（外部文档命名冲突，照 legacy 保留、不合并）。**Q1–Q6 推荐不变**（parity-first + 仓库不变式 + 整族清零原则）；不写实现代码。 |
| **r3** | 2026-12-14 | **P0 完成**：清点复核（23 板 / 19 iNES 号 / 4 UNIF-only / 3 别名 / A1 62 含 14 B 类 / 引擎调用面 / 11 静态量，附录 A 无修正）；**Q1–Q6 业主按建议全部通过**（§2.7 裁决记录）；5 个既有金标 SHA256 与基线冻结（§A.4；mapper crate 本机实测 **104/0**，ctest 清单 61 项与归档一致）。**环境发现**：**B1** 缺 `cbindgen.exe`（`build.rs` 以外部可执行文件调用；已 `cargo install cbindgen --version 0.29.4`，与 `Cargo.lock` 一致）；**B2** MSVC 14.52 拒绝 `ppu_rendering.cpp` 的 `bgdata` 前向引用（`C2065`）；**B3** `endian.h` 21 处 `int [[nodiscard]]` 触发 `C5240` 并在 `/WX` 目标变错（`C2220`）。⇒ 待选「源码兼容小补丁」或「VS 2022 Build Tools」后再进 P1；本机 ctest 复跑阻塞，读数沿用 v2.1.2 归档。**未改 `src/`、未改金标；`git diff` 仅 `docs/plans/`。** |
| **r13** | 2026-12-16 | **本批更正与修复台账入档（§十一）+ 计划正文订正**：按业主要求，如实记录 P0 → P3 期间的全部更正与返工——**工具链 7 条**（T1 cbindgen 缺失、T2 B2 `bgdata` 前向声明、T3 B3 `[[nodiscard]]` 位置含**首轮漏改 5 处内联函数**、T4 需初始化 VS 开发环境、T5 **CMake PCH 缓存旧生成头**、T6 PCH 重建引发全量重编需续跑、T7 删除需走可恢复回收站）、**实现与期望 10 条**（**I1 上下文级 dipswitch 指针覆盖板级指针 ⇒ mapper 60 丢 `DIPSW` 块**、I2 手抄期望值算错（实现正确）、I3 G-146 的 `u16\|u32`、**I4–I6 行为指纹三次编码返工**（绝对偏移 → `base - A` → 开放总线读）、I7 227/242 的读 handler 是 `CartBR`、I8 Init 声明缺失、**I9 编译器强制提前删除 legacy ⇒ P4 范围缩小**、I10 指纹重抓）、**流程 3 条**（F1 捕获跑了三次、F2 两轮 legacy 往返、F3 临时工具已删）。**同时订正计划正文与实际做法不符处**：P3 步骤 1（**没有** B/C 状态体金标，锚是行为指纹）、P3 步骤 4（B/C 18 板**没有**逐板 op 级表，改为 legacy 指纹 + profile 常量锁）、P3 步骤 5（**没有**新增 ROM 夹具）、P4 步骤 1（删除已在 P3 完成）。 |
| **r12** | 2026-12-16 | **P3 完成（B 类 14 板 + C 类 4 板，`49e7f25`）**：**Rust 侧** profile 表扩到 23 板——B 类 174/200/201/202/204/212/213/214/217/227/229/231/242/261 与 C 类 sentinel 302(190in1)/303(43272)/304(G-146)/305(NTD-03)，18 个 sync 逐条手抄 legacy；新增 `ReadKind::M212`/`Unl43272`、`ResetKind::Unl43272Zero`（`latche=0` + re-sync，**忽略**自身 init 0x0081）；mapper 227 的 CHR 写保护走 **op 15**（`!battery && latche&0x80` ⇒ `writable=0`），227/242 的 WRAM 与 `setprg8r(0x10,…)` 逐字复刻；43272 保留「注册 `DIPSW` 但从不读」的怪癖。**C++ 侧**桥接补 2 个读 handler（212 的 `(A&0xE010)==0x6000 ⇒ |0x80`、43272 的 `CartBR(A&0xFE)`），并新增 `addr_latch_read_handler(id)`（读 handler 身份查询）。**单一拓扑**：14 块 B 类板首次注册（此前**未注册**，loader 直接拒绝），C 类 4 板经 `UnifMapperEntryRegister` 以 sentinel 302–305 注册（`find_mapper(302..305)` 仍 null）；`mapper_load_test` 的 **A1 名单 62 → 48**（235 个 bmap 号 = registered 187 + sweep-listed 48）。⚠️ **legacy 机制在 P3 一并删除**（编译器强制）：迁完 23 板后 `Latch_Init`/`LatchPower`/`LatchWrite`/`LatchReset`/`LatchClose`/`StateRestore` 与 11 个静态量整体成为未引用代码，`/W4 /WX` 下 C4505 直接报错 ⇒ `src/boards/addrlatch.cpp` 现在只剩 23 个蹦床 + 23 个注册；**P4 保留 G7/G10 守卫与 L1–L10 变异腿**。**证据链（Q5）**：先用**临时** legacy 捕获工具跑 18 块板的 legacy 实现（power + 7 次 latch 写 + reset），把总线状态记成 `tests/fixtures/golden_addrlatch_fingerprint.txt`（PRG/CHR 页指针按**相对本驱动缓冲的原始偏移**记录、引擎自有页记 foreign、CHR-RAM 标志），**临时工具在 P3 末尾删除**（再跑就是 Rust 自证，Q5 明令不算）；永久测试 `mapper_addrlatch_fingerprint_test` 用 Rust 路径重放同一序列并逐步比对 ⇒ **217/0**；A 类金标测试 `mapper_addrlatch_golden_test` **40/0**。**实测**：mapper crate **127/0**、`ctest -LE perf` **67/67**、`mapper_byte_diff` **175 案 169 pass / 6 skip / 0 fail（读数不变）**、`mapper_load_test` **10/10**、许可证头 EXIT=0；`golden_mapper/*.bin`、`golden_savestate_hashes.json`、`tests/tests.json`、`datalatch.cpp` **零改动**。⚠️ 过程中三次自我更正：① 指纹最初记录页指针的绝对值 ⇒ 跨进程不可比，改为相对偏移；② `base - A` 的编码使 16 KiB 窗口落在缓冲外 ⇒ 改记原始偏移 + foreign 标记；③ 读 handler 返回的**开放总线值**来自 CPU 的 DB 锁存（跨进程不稳定）⇒ 指纹只记映射，读 handler 另用「id → 函数指针」断言。 |
| **r11** | 2026-12-16 | **P2 完成（A 类 5 板迁移到 Rust，`21a1304`）**：**Rust 侧**新建 `boards/addrlatch/{mod.rs,profiles.rs}`——共享核心（**16 位 latch word** `Box<u16>`、共享 `dipswitch` `Box<u8>`、WRAM 预留）+ 5 行 profile 表（58/59/60/61/92），5 个 sync 逐条手抄 legacy；`ffi.rs` 增 `Board::AddrLatch` 变体与分派（**先问 datalatch 家族、再问 addrlatch**，未知码仍 `BadSpec`）、`MapperInit` 字段（`latche_len=2`、`dipswitch_ptr`、`wram`、`battery`、`mapper_number`）、power/write/reset/resync/snapshot 各相位接入，`core/mod.rs` 增 `MapperSpec::addrlatch()` 投影。**C++ 侧**新建 `src/mapper_addrlatch_rust.{h,cpp}`（**第 3 个、也是唯一调用本族 C ABI 的 TU**）：写 handler **存地址**（bus value 传 0，legacy 从不读总线）、两个自定义读 handler（60 → dipswitch、59 → 0，其余 `CartBROB`）、`LATC` 注册为 **2 字节**、`DIPSW` 仅 mapper 60 注册、复位相位 thunk、16 字节状态体由 Rust 产出；`src/boards/addrlatch.cpp` 5 个 Init 改蹦床 + 5 个注册工厂改 `RustAddrLatchCart` + **A 类 legacy sync/read/reset 实现删除**（不留死代码）；`simple_carts.h` 删除 5 个旧 Cart 类；`src/CMakeLists.txt` 登记新桥。**G2 守卫同提交扩为 3 个 bridge**。**新 ctest** `mapper_addrlatch_golden_test`（ctest **65→66**，**40/0**）：5 块板的 16 字节状态体与**既有 legacy 金标逐字节一致**；`LATC` 块为 2 字节且不存在 1 字节 LATC；`DIPSW` 块仅 mapper 60 存在。**Rust 单测 +12**（mapper crate **114→126**）：profile 常量、5 板 power op 表（手抄）、写存地址不存值、mapper 92 的 **16 位** `>= 0x9000` 比较、mapper 60 的 reset **只推进 dipswitch**（不重置 latch、不 re-sync）、默认 reset 复位并 re-sync、16 字节状态体、共享字节地址稳定。**实测**：mapper crate **126/0**、`ctest -LE perf` **66/66**、`mapper_byte_diff` **175 案 169 pass / 6 skip / 0 fail（读数不变）**、许可证头 EXIT=0；`golden_mapper/*.bin`、`tests/tests.json`、`datalatch.cpp`、`mapper_load_test.cpp`（**A1 名单仍 62**）**零改动**。⚠️ 一处实现更正：`create` 中上下文级 dipswitch 指针会**覆盖**板级指针（mapper 60 的 `DIPSW` 因此缺失，被新 ctest 抓出）⇒ 改为「**板级优先，null 时才回落上下文槽**」。 |
| **r10** | 2026-12-16 | **P1-e 完成（D5 op kind 15，`f8096d0`，单独提交单独评审）**：`OpKind::SetChrMappingWritable = 15`（`plan.rs`）· `build.rs` 常量块 +1 个 `#define`（生成头可见）· 执行器 +1 个 case（`SetupCartCHRMapping(aux, g_bus.chr_ptr()[aux], a, b)`——**chip 的当前缓冲是输入**，与 legacy mapper 227 的 `SetupCartCHRMapping(0, chr_ptr[0], 0x2000, writable)` 同形）+ `static_assert` · 编号锁扩到 **1..=15**（无洞无重）· 生成头锁 +1 条。新增 ctest `mapper_op_setchrmapping_test`（ctest **64→65**，**11/0**）：kind 15 被施加而非被拒 · `writable=0` 打开 CHR-RAM 写保护、`writable=1` 复原 · `aux` 选中 chip（另一 chip 不受影响）· chip 的缓冲与尺寸保持不变 · 未知 kind 仍为硬错误。**实测**：mapper crate **114/0**、`ctest -LE perf` **65/65**、许可证头 EXIT=0、`src/boards/` 与金标零改动。 |
| **r9** | 2026-12-16 | **P1-d 完成（D4 `dipswitch` 共享字节，`e8d5cd6`）**：Rust 新增 `dipswitch` 模块（`Dipswitch`：`Box<u8>` 单元 + `get`/`set`/`bump`；`bump` 逐字复刻 legacy `BMCD1038Reset` 的 `(dipswitch+1)&3`，**不重置 latch、不 re-sync**）· `MapperCtx` 增 `dipswitch: Option<Dipswitch>`，`dipswitch_ptr()` 出地址、`create` 把地址填进 `MapperInit.dipswitch_ptr`（**ABI 布局未动、`ABI_REVISION` 未二次升**）· `dipswitch::board_dipswitch(board)` 是**预留接缝**（mapper 60 与 UNIF 43272 的号段随 P2/P3 到齐才点亮，今天全族仍报 null）。C++ 侧新增 `mapper_exec::register_dipswitch_state(uint8_t*)`（注册 `AddExState(dip, 1, 0, "DIPSW")`，null 不注册）。新增 ctest `mapper_dipswitch_state_test`（ctest **63→64**，**11/0**）：**可观察量是存档本身**——引擎把每个 ex-state 块写成 `<4 字节 tag><4 字节 size><数据>`，故注册后存档里出现 tag `"DIPS"`（`"DIPSW"` 的第 5 个字符不属于 4 字节 tag）+ size 1 + 活字节值；未注册 / null 指针 ⇒ 无该块；改字节 ⇒ 块值跟随（证明是活指针而非拷贝）；NROM 与 datalatch 经 ABI 报 null。Rust 单测 +5（单元语义 / bump 回绕 / 全族 null / ctx 报地址且共享）。**实测**：mapper crate **114/0**、`ctest -LE perf` **64/64**、许可证头 EXIT=0、金标与 `src/boards/` 零改动。 |
| **r8** | 2026-12-16 | **P1-c 完成（D3 读/写 handler id 接线，`3155a00`）**：`plan.rs` 新增 6 个 handler id，**独立号段 16..21**（既有 0/0/1 零改动）：`HANDLER_CART_BROB=16`（**不用 0**——id 0 被执行器特判为引擎 `CartBR`，开放总线读必须走真实表项）· `ADDRLATCH_BMCD1038_READ=17` · `ADDRLATCH_UNL43272_READ=18` · `ADDRLATCH_M59_READ=19` · `ADDRLATCH_M212_READ=20` · `ADDRLATCH_WRITE=21`。`build.rs` 常量块 +6 个 `#define`（生成头可见）· `mapper_rust_exec.cpp` +6 条 `static_assert`（编号漂移即编译失败）· Rust 锁：新增「号段冻结 + 两两互斥」测试、生成头锁扩到 6 个新常量 ⇒ mapper crate **109/0**。执行器本身**零改动**：`Env.reads`/`Env.writes` + `find_read`/`find_write` 本就表驱动，`INSTALL_READ`/`INSTALL_WRITE` 的 aux==0 语义不变。新增 ctest `mapper_handler_table_test`（ctest **62→63**）：手工 Env 表 + 手工 plan 驱动共享执行器，**28/0** 断言——id 0 在无表时仍装引擎 `CartBR`/`CartBW` · 5 个读 id 与 1 个写 id 按表分派并落在指定区间 · 未知 id（读/写）仍为硬错误（计数 + 置 `init_failed` + 区间不被改动）· 读写两表互相独立（写 id 用于 `InstallRead`、读 id 用于 `InstallWrite` 均被拒）· 表中缺项的已知 id 亦被拒。**实测**：全量构建 EXIT=0（1112 步，需触碰 `fceux11_core` 的 `cmake_pch.hxx` 以重建 PCH）、`ctest -LE perf` **63/63**、许可证头 EXIT=0；`src/boards/` 与金标零改动。 |
| **r7** | 2026-12-15 | **P1-b 完成（Reset 相位 FFI，`df70e19`）**：新增 `fceux11_mapper_reset(ctx, plan) -> i32`（符号 8→9，ABI 仍为 4）。null 参数返回 `NullPointer`、已关闭 ctx 返回 `BadState`；NROM 与 datalatch 均成功返回 0 并把 plan 清空（**空 plan**），datalatch 不触碰 latch 字节（按 profile 归 addrlatch P2+）。Rust 单测 4 条新增（NROM 空 plan / datalatch 空 plan+不动 latch / null 拒绝 / 关闭 ctx BadState）⇒ mapper crate **108/0**。生成头已含 `int32_t fceux11_mapper_reset(struct MapperCtx *ctx, struct Plan *plan);`。新增 ctest 项 `mapper_reset_phase_test`（`tests/f11qa/boards/mapper_reset_phase_test.cpp`，C++ 侧经生成头直调 ABI，**14/0** 断言，含 probe==4、layout 字段值、null 拒绝）⇒ ctest **61→62 项**。**实测**：全量构建 EXIT=0、`ctest -LE perf` **62/62**、许可证头 EXIT=0；`src/boards/` 与金标零改动。本次构建重生成头后同样需触碰 PCH hxx（首轮构建超时于 1092/1109，续跑完成，非代码问题）。 |
| **r6** | 2026-12-15 | **P1-a 完成（16 位 latch 预留 + `MapperInit` 扩展，`4bd933d`）**：`MapperInit` 一次性新增 `latche_len: u32`（填 `wram_len` 后的 4 字节空洞，offset 20）与 `dipswitch_ptr: *mut u8`（offset 32）；总尺寸 40→**48**、align 8；`ABI_REVISION` 3→**4**（`lib.rs` 测试同步）。`ffi.rs`：`create` 对 datalatch 设 `latche_len=1`、`dipswitch_ptr=null`，NROM 保持 0/null；布局锁扩为 size/align + 8 个 `offset_of!`，并新增字段断言（NROM latche_len=0、latch latche_len=1、dipswitch_ptr=null）。C++ `mapper_latch_rust.cpp` 加 9 条 `static_assert`（size/align/关键 offset）。生成头 `src/rust/fceux11_rust.h` 重生成含新字段（该文件未入库）。**实测**：`cargo test -p fceux11-mapper --lib` **104/0**；C++ 全量构建 EXIT=0；`ctest -LE perf` **61/61**；专项 mapper0 **64/0** · latch **40 用例/615 断言/0** · byte-diff **169 pass/0 fail**（6 skip 保持）· `mapper_load_test` **10/10** · `unif_load_test` **26/0**；许可证头 EXIT=0；`src/boards/` 与金标零改动。⚠️ **本机构建注意**：CMake PCH 缓存了旧 `MapperInit`，改生成头后需触碰 `build/src/CMakeFiles/{fceux11_core,fceux11_drivers_qt}.dir/cmake_pch.hxx` 触发 PCH 重建，否则 cl 按旧头报 C2338/C2039。 |
| **r5** | 2026-12-15 | **P1 前置门解除（B2/B3 源码兼容补丁，`f09b129`）**：业主选定方案 (a)。B2 `src/ppu_rendering.cpp` 在 `struct BGData` 前补 `struct BGData; extern BGData bgdata;`（+3 行）；B3 `src/utils/endian.h` 21 处 `int [[nodiscard]]` → `[[nodiscard]] int`、5 处 `inline int [[nodiscard]]` → `[[nodiscard]] inline int`（MSVC 14.52 否则仍报 C5240）。**本机实测**：全量构建 EXIT=0（VS 18/MSVC 14.52 + Ninja；需先 `Launch-VsDevShell.ps1 -Arch amd64 -HostArch amd64` 初始化环境）；`ctest -LE perf` **61/61**（100% passed，0 failed，201.4s）；`cargo test -p fceux11-mapper --lib` **104/0**；许可证头检查 EXIT=0（674 scanned / 58 whitelisted）；`git diff` 仅上述 2 个源文件，金标/指纹/期望值零改动。**未改行为**（仅为声明前向与属性位置）。P1 可启动。 |
| **r4** | 2026-12-14 | **P0 收口后的计划修订**（只改文档，不改行为/范围）：① 头部坐标补 P0 收口提交 `b7dbf5f`；② 修正 **P1-a/P1-d 的重复与顺序**——`latche_len` + `dipswitch_ptr` 在 P1-a **一次性**入 `MapperInit`（布局只改一次、`ABI_REVISION` 只升一次 3→4），P1-d 只做 dipswitch 语义与 C++ `"DIPSW"` 注册（不二次动 ABI）；③ 新增 **P1 前置门**（B2/B3 未决前不启动 P1）；④ §1.7 标注「归档读数 vs 本机实测（§A.4）」；⑤ §七 增 **R11**（VS 2026 vs CI VS 2022 工具链不一致）；⑥ §八 增第 7 条环境前置登记；⑦ 附录 A 标题改「定稿（复核无修正）」。Q1–Q6 裁决与 23 板清点结论不变。 |

---

## 十、附录 A · P0 清点定稿（2026-12-14 读码 → P0 复核：无修正）

> 逐板 Op 级期望表的权威来源是 legacy `src/boards/addrlatch.cpp` 的 `*Sync` 原文；
> 本附录按原文抄录（**手抄，不派生自实现**），P2/P3 的 Rust 锁以此为准。
> `set*/setmirror/SetupCartCHRMapping` 的顺序即 legacy 调用顺序。

### A.1 共享层（全板一致）

- 写窗口：`0x8000-0xFFFF`（写处理器把**地址 A** 存入 `uint16 latche`，忽略写入值 V）。
- 读窗口：`0x6000-0xFFFF`。无 WRAM：`defread`（默认 `CartBROB`，或 §1.2 的 4 个自定义之一）；
  有 WRAM（227/242）：`CartBR`；写窗口 `0x6000-0x7FFF` 为 `CartBW` + `FCEU_CheatAddRAM(8, 0x6000, WRAM)`。
- 电源：`latche = latcheinit; sync;` 再装窗口（latch 写窗口最后装）。
- 存档：`WRAM`（若有）→ `LATC`（2 字节）→ `DIPSW`（仅 60 与 `43272`）。
- 状态体（Cart 层）：16 字节 `MapperStrategyA` 默认体（A 类金标实测 `[mapper,0,0,0]`）。

### A.2 23 板 sync 原文（逐条抄录）

| # | 板 | `latcheinit` | sync 动作（legacy 原文语义） |
|---|---|---|---|
| 1 | 60 BMCD1038 | `0x0000` | `if (latche & 0x80) { setprg16(0x8000, (latche & 0x70) >> 4); setprg16(0xC000, 同); } else setprg32(0x8000, (latche & 0x60) >> 5); setchr8(latche & 7); setmirror(((latche & 8) >> 3) ^ 1);` |
| 2 | UNIF 43272 | `0x0081` | `if ((latche & 0x81) == 0x81) setprg32(0x8000, (latche & 0x38) >> 3); else FCEU_printf(...); setchr8(0); setmirror(0);` |
| 3 | 58 BMCGK192 | `0x0000` | `if (latche & 0x40) { setprg16(0x8000, latche & 7); setprg16(0xC000, 同); } else setprg32(0x8000, (latche >> 1) & 3); setchr8((latche >> 3) & 7); setmirror(((latche & 0x80) >> 7) ^ 1);` |
| 4 | 59 | `0x0000` | `setprg32(0x8000, (latche >> 4) & 7); setchr8(latche & 0x7); setmirror((latche >> 3) & 1);` |
| 5 | 61 | `0x0000` | `if (((latche & 0x10) << 1) ^ (latche & 0x20)) { setprg16(0x8000, ((latche & 0xF) << 1) | ((latche & 0x20) >> 4)); setprg16(0xC000, 同); } else setprg32(0x8000, latche & 0xF); setchr8(0); setmirror(((latche >> 7) & 1) ^ 1);` |
| 6 | 92 | `0x80B0` | `reg = latche & 0xF0; setprg16(0x8000, 0); if (latche >= 0x9000) { 0xD0: setprg16(0xC000, latche & 15); 0xE0: setchr8(latche & 15); } else { 0xB0: setprg16(0xC000, latche & 15); 0x70: setchr8(latche & 15); }` |
| 7 | 174 | `0x0000` | `if (latche & 0x80) setprg32(0x8000, (latche >> 5) & 3); else { setprg16(0x8000, (latche >> 4) & 7); setprg16(0xC000, 同); } setchr8((latche >> 1) & 7); setmirror((latche & 1) ^ 1);` |
| 8 | 200 | `0xFFFF` | `setprg16(0x8000, latche & 7); setprg16(0xC000, latche & 7); setchr8(latche & 7); setmirror((latche & 8) >> 3);` |
| 9 | 201 | `0xFFFF` | `setprg32(0x8000, latche & 3); setchr8(latche & 3);` |
| 10 | 202 | `0x0000` | `mirror=latche&1; bank=(latche>>1)&7; select=(mirror & (bank>>2)); setprg16(0x8000, select ? (bank & 6) : bank); setprg16(0xC000, select ? ((bank & 6) | 1) : bank); setmirror(mirror ^ 1); setchr8(bank);` |
| 11 | 204 | `0xFFFF` | `tmp2=latche&0x6; tmp1=tmp2+((tmp2==0x6)?0:(latche&1)); setprg16(0x8000, tmp1); setprg16(0xC000, tmp2+((tmp2==0x6)?1:(latche&1))); setchr8(tmp1); setmirror(((latche>>4)&1)^1);` |
| 12 | 212 | `0x0000` | `if (latche & 0x4000) setprg32(0x8000, (latche >> 1) & 3); else { setprg16(0x8000, latche & 7); setprg16(0xC000, latche & 7); } setchr8(latche & 7); setmirror(((latche >> 3) & 1) ^ 1);` |
| 13 | 213 | `0x0000` | `if (latche & 0x40) { setprg16(0x8000, latche & 7); setprg16(0xC000, latche & 7); } else setprg32(0x8000, (latche >> 1) & 3); setchr8((latche >> 3) & 7); setmirror(((latche & 1) ^ ((latche >> 6) & 1)) ^ 1);` |
| 14 | 214 | `0x0000` | `setprg16(0x8000, (latche >> 2) & 3); setprg16(0xC000, (latche >> 2) & 3); setchr8(latche & 3);` |
| 15 | 217 | `0x0000` | `setprg32(0x8000, (latche >> 2) & 3); setchr8(latche & 7);` |
| 16 | 227 | `0x0000` | 先 CHR 开关：`if (!hasBattery && (latche & 0x80) == 0x80) SetupCartCHRMapping(0, chr_ptr[0], 0x2000, 0) else (..., 1);` 令 `S=latche&1; p=((latche>>2)&0x1F)+((latche&0x100)>>3); L=(latche>>9)&1;` 若 `(latche>>7)&1`：`S ? setprg32(0x8000, p>>1) : {setprg16(0x8000,p); setprg16(0xC000,p)}`；否则 `S ? (L ? {setprg16(0x8000,p&0x3E); setprg16(0xC000,p|7)} : {setprg16(0x8000,p&0x3E); setprg16(0xC000,p&0x38)}) : (L ? {setprg16(0x8000,p); setprg16(0xC000,p|7)} : {setprg16(0x8000,p); setprg16(0xC000,p&0x38)})`；`setmirror(((latche>>1)&1)^1); setchr8(0); setprg8r(0x10,0x6000,0);` |
| 17 | 229 | `0x0000` | `setchr8(latche); if (!(latche & 0x1e)) setprg32(0x8000, 0); else { setprg16(0x8000, latche & 0x1F); setprg16(0xC000, latche & 0x1F); } setmirror(((latche >> 5) & 1) ^ 1);` |
| 18 | 231 | `0x0000` | `setchr8(0); if (latche & 0x20) setprg32(0x8000, (latche >> 1) & 0x0F); else { setprg16(0x8000, latche & 0x1E); setprg16(0xC000, latche & 0x1E); } setmirror(((latche >> 7) & 1) ^ 1);` |
| 19 | 242 | `0x0000` | `setchr8(0); setprg8r(0x10, 0x6000, 0); setprg32(0x8000, (latche >> 3) & 0xf); setmirror(((latche >> 1) & 1) ^ 1);` |
| 20 | UNIF 190in1 | `0x0000` | `setprg16(0x8000, (latche >> 2) & 7); setprg16(0xC000, (latche >> 2) & 7); setchr8((latche >> 2) & 7); setmirror((latche & 1) ^ 1);` |
| 21 | 261 BMC810544CA1 | `0x0000` | `bank = latche >> 7; if (latche & 0x40) setprg32(0x8000, bank); else { setprg16(0x8000, (bank << 1) | ((latche >> 5) & 1)); setprg16(0xC000, 同); } setchr8(latche & 0x0f); setmirror(((latche >> 4) & 1) ^ 1);` |
| 22 | UNIF NTD-03 | `0x0000` | `prg=((latche>>10)&0x1e); chr=((latche&0x0300)>>5)|(latche&7); if (latche & 0x80) { setprg16(0x8000, prg | ((latche>>6)&1)); setprg16(0xC000, 同); } else setprg32(0x8000, prg >> 1); setchr8(chr); setmirror(((latche >> 10) & 1) ^ 1);` |
| 23 | UNIF G-146 | `0x0000` | `setchr8(0); if (latche & 0x800) { setprg16(0x8000, (latche & 0x1F) | (latche & ((latche & 0x40) >> 6))); setprg16(0xC000, (latche & 0x18) | 7); } else { if (latche & 0x40) { setprg16(0x8000, latche & 0x1F); setprg16(0xC000, latche & 0x1F); } else setprg32(0x8000, (latche >> 1) & 0x0F); } setmirror(((latche & 0x80) >> 7) ^ 1);` |

### A.3 读取/复位/特殊行为速查

- 自定义读 handler：60（`0x100 → dipswitch`）· `43272`（`0x400 → CartBR(A & 0xFE)`）·
  59（`0x100 → 0`）· 212（`(A & 0xE010) == 0x6000 → CartBROB(A) | 0x80`）。
- reset 覆盖：60（`dipswitch=(dip+1)&3`，无 sync）· `43272`（`latche=0; sync`）。
- 227 额外：`hasBattery = info->battery`；`SetupCartCHRMapping` 每次 sync 调（op kind 15）。
- `SAPower` 式无（那是 sachen）；本族无 IRQ、无 PPU hook、无扩展音频、无 CPU 时间戳依赖。

### A.4 P0 基线冻结（2026-12-14 实测）

**既有金标 SHA256**（`tests/fixtures/golden_mapper/`，5 个体长均 16 字节 `[mapper,0,0,0]`）：

| 文件 | SHA256 |
|---|---|
| mapper58.bin | `56de7d9358d93763987402cb7df2bb4a074518b5c0a3081f265447f6334ebee7` |
| mapper59.bin | `6210634d4d3e782389830858c715c3740e8a4af2ab08babe24749e12129873e4` |
| mapper60.bin | `b9cc75923efda470c4191843598fd171fdc3a1a46f7a7bf7227a899c78aee541` |
| mapper61.bin | `3547a948b197fe85843996ca186461b05960bc1cee90f09413bbc685d33e6f64` |
| mapper92.bin | `9057dd6f7be7985a3622c01a8e365c0397ebce5efb6f7eab021309ae9fdd5c5f` |

**门禁读数**：

| 门禁 | 读数 | 来源 |
|---|---|---|
| `cargo test -p fceux11-mapper --lib` | **104 passed / 0 failed** | 本机实测（root crate 构建生成 `src/rust/fceux11_rust.h` 后；先于 root build 的 standalone 跑为 103/1，因缺该头，属锁测试注释预告） |
| `ctest -N -LE perf` | **Total Tests: 61** | 本机实测（测试清单与归档一致） |
| `ctest -LE perf` | **61 / 61** | v2.1.2 收口归档读数（本机复跑被 B2/B3 阻塞，见 §四 P0 收口 #4） |
| `mapper0_golden_test` | 64 / 0 | v2.1.2 归档 |
| `mapper_latch_golden_test` | 40 用例 / 615 断言 / 0 失败 | v2.1.2 归档 |
| `mapper_byte_diff` | 175 案：169 pass / 6 skip / 0 fail（addrlatch 5 案） | v2.1.2 归档 + 本机清单复核 |
| `mapper_load_test` | 10 / 10 | v2.1.2 归档 |
| `unif_load_test` | 26 / 0 | v2.1.2 归档 |

**其他计数（本机复核）**：`golden_mapper/*.bin` **152** · `tests/fixtures/mapper_*.nes` **196** ·
5 个 addrlatch 金标体长 16 · `kUnregisteredBoardPowerMappers` **62** 条（其中本族 B 类 **14** 条；**P3 后为 48 条**，见 r12） ·
`mapper_byte_diff` 用例 **175**（addrlatch 5：mapper58/59/60/61/92）。
---

## 十一、本批更正与修复台账（2026-12-15 ~ 2026-12-16）

> **为什么要立这份台账**：本批（P0 → P3）**不是**一次写对的迁移。过程中出现了：工具链不兼容
> （VS 2026 / MSVC 14.52）、CMake **PCH 缓存旧生成头**造成的「改了却没生效」、一处**真实的
> 实现缺陷**、多处**手抄期望值算错**、以及行为指纹的**三次编码返工**。下面逐条记录
> **现象 → 根因 → 处置 → 谁抓到的 → 证据**，供 P4 及后续家族复用。

### 11.1 工具链与构建环境（7 条）

| # | 阶段 | 现象 | 根因 | 处置 | 检出者 |
|---|---|---|---|---|---|
| **T1** | P0 | `cargo build` 失败：`cbindgen.exe` 找不到 | `src/rust/build.rs` 以**外部可执行文件**调用 cbindgen（`[build-dependencies]` 满足不了） | `cargo install cbindgen --version 0.29.4`（与 `Cargo.lock` 一致） | 构建日志 |
| **T2** | P0 | `src/ppu_rendering.cpp` C2065：`bgdata` 未声明 | MSVC 14.52（VS 2026）拒绝「类定义之后引用全局实例」；CI 用 VS 2022 不受影响 | 在 `struct BGData` 前补 `struct BGData; extern BGData bgdata;`（+3 行，行为不变） | 全量构建 |
| **T3** | P0 | `src/utils/endian.h` C5240 →（`/WX` 目标）C2220 | 21 处 `int [[nodiscard]]` 的属性位置 MSVC 14.52 不接受 | 全部改为 `[[nodiscard]] int`。**首轮只改到 16 处**，5 处内联函数仍是 `inline int [[nodiscard]]` ⇒ 二次构建再报 ⇒ 再改为 `[[nodiscard]] inline int` | 构建日志（两轮） |
| **T4** | P0 | 编译报「无法打开包括文件 `string.h`」 | 直接 `cmake --build` 时 MSVC 环境未初始化（INCLUDE/LIB 缺失） | 先 `Launch-VsDevShell.ps1 -Arch amd64 -HostArch amd64` 再构建 | 首次构建失败 |
| **T5** | P1-a | 改了 Rust 重新生成的 `src/rust/fceux11_rust.h` 后，C++ 侧仍按**旧** `MapperInit` 编译（C2338 / C2039） | **CMake 预编译头（PCH）缓存了旧生成头**，ninja 不会因为 PCH 内被包含的头变化而重建 PCH | 触碰 `build/src/CMakeFiles/{fceux11_core,fceux11_drivers_qt}.dir/cmake_pch.hxx` 触发 PCH 重建 | P1-a 编译失败 |
| **T6** | P1-b / P3 | 单次构建跑满 1200 s 仍未结束 | T5 的 PCH 重建会引发近乎**全量重编**（~1110 步、20+ 分钟） | 构建改为**续跑**（ninja 增量），不重来 | 构建超时日志 |
| **T7** | P3 | 删除临时文件被本地安全策略拒绝（`Remove-Item`） | 策略要求可恢复删除 | 走受信任的回收站启动器（`mavis-trash-*.cmd`，文件可恢复） | 策略提示 |

### 11.2 实现缺陷与期望值更正（10 条）

| # | 阶段 | 现象 | 根因 | 处置 | 检出者 / 证据 |
|---|---|---|---|---|---|
| **I1** | **P2** | mapper 60 的存档里**没有 `DIPSW` 块** | `fceux11_mapper_create` 先填了板级 `dipswitch_ptr`，**随后又被上下文级指针覆盖**（P1-d 的通用接缝 `board_dipswitch()` 对本族返回 `None`） | 改为**板级优先**：板级为空时才回落上下文槽 | 新增的 `mapper_addrlatch_golden_test`（P2） · `21a1304` |
| **I2** | P2 | Rust 单测 `a_write_stores_the_address_not_the_value` 红 | **手抄期望值算错**：把 `0x8123` 的 bit7 当成 1（实际为 0）⇒ 期望的 CHR bank（`>>3 & 7`）与 mirror（`&0x80 >>7 ^1`）都错 | **实现正确、期望值错** ⇒ 按 legacy 源码逐位复核后改正期望 | Rust 单测 · `21a1304` |
| **I3** | P3 | Rust 编译错 E0308 / E0277（`u16 \| u32`） | G-146 的 `(latche & 0x1F) \| (latche as u32 & extra)` 两侧类型不一致 | 统一为 u32 运算（语义不变） | Rust 编译器 · `49e7f25` |
| **I4** | **P3** | legacy 指纹与 Rust 指纹在 **PRG 页 12–15** 逐字节不同 | 指纹记的是页指针的**绝对偏移**，而页 12–15 属引擎自有页（CPU RAM 区），其指针是**跨进程地址** | 指纹只记「属于本驱动缓冲」的页，其余记 `foreign` | `mapper_addrlatch_fingerprint_test` |
| **I5** | P3 | 修正后 16 KiB 窗口的页又被判成 foreign | 引擎把页指针存成 **`base - A`**（`Bus::setprg16`），窗口基址被减掉 ⇒ 指针落在缓冲**之外** | 改记**原始偏移**（随 bank 变化、跨进程稳定），仅当偏移超出 `0x10000 + size` 才记 foreign。为确认该编码，写了**一次性探针** `tmp_prg_probe` 实测 `setprg16` 的页覆盖与 `base - A` 行为（测完删除） | 一次性探针 + 指纹测试 |
| **I6** | P3 | 指纹里的**读字节**每次运行都不同 | 开放总线读 `CartBROB` 在未映射页返回 `g_cpu` 的 **DB 锁存**（进程相关） | 指纹只记**映射**（页指针 + CHR-RAM 标志）；读 handler 的**身份**另用「id → 函数指针」断言（桥接新增 `addr_latch_read_handler(id)`） | 指纹测试 |
| **I7** | P3 | 指纹测试红：227 / 242 的读 handler 不符 | 探针板表把两板写成 `CART_BROB`(16)，但 legacy 对**有 WRAM** 的板装的是 `CartBR`(id 0) | 探针表改为 0；桥接 `addr_latch_read_handler` 补 `case 0 → CartBR` | 永久指纹测试 |
| **I8** | P3 | C++ 编译 C2065：23 个 Init 未声明 | 重写 `addrlatch.cpp` 时没引入声明头 | 补 `#include "ines.h"` / `#include "unif.h"`（与 `src/boards/235.cpp` 同款惯例） | C++ 编译器 · `49e7f25` |
| **I9** | **P3（范围变更）** | 迁完 23 板后 C4505（未引用的本地函数） | legacy 机制整体成为**未引用代码**，而本仓 `/W4 /WX` 把它当错误 | **P3 提前执行 P4 的「删除 legacy」部分**：`addrlatch.cpp` 只剩 23 个蹦床 + 23 个注册 ⇒ **P4 范围缩小为守卫 + 变异腿** | C++ 编译器 · `49e7f25`（r12/r13 订正） |
| **I10** | P3 | 永久测试与 legacy 指纹比对红 | I4 / I5 / I6 三次编码返工 ⇒ 指纹格式变了三次 | legacy 指纹**重抓两次**（见 §11.3） | 指纹测试 |

### 11.3 流程与证据链的返工（3 条）

| # | 事项 | 实际情况 |
|---|---|---|
| **F1** | **Q5 的「一次临时捕获」** | 因 I4 / I5 / I6 三次编码修正，临时 legacy 捕获工具**跑了三次**、指纹**重抓两次**。最后一次（编码稳定后）才满足 Q5「锚必须来自 legacy 实现」的要求。 |
| **F2** | **临时还原 legacy 实现** | 每次抓锚前要把 `src/boards/addrlatch.cpp` 临时还原为 legacy 版（`git checkout HEAD -- src/boards/addrlatch.cpp`，HEAD 仍是 P2 的提交），抓完再恢复新版并删除临时工具 ⇒ 期间 `addrlatch.cpp` 有**两轮「legacy ↔ 新版」往返**。 |
| **F3** | **临时工具的处置** | 捕获工具（`mapper_addrlatch_legacy_capture_test.cpp`）与诊断探针（`tmp_prg_probe.cpp`）**都在 P3 结束前删除**；仓库只留**永久**的指纹测试与指纹文件（`tests/fixtures/golden_addrlatch_fingerprint.txt`）。理由：工具再跑就是「Rust 自证」，Q5 明令不算。 |

### 11.4 给后续批次的教训

1. **手抄表必须逐位对照 legacy 源码**，不能凭直觉（I2）。本批唯一一次「实现 vs 期望」的分歧最后证明是**期望值**错 —— 但那次分歧能被发现，正因为期望表是手抄的。
2. **要跨进程比较的语义，先问「这个值依赖进程状态吗」**（I4 / I6）。页指针与开放总线读都是典型。
3. **改生成头 ≠ 改了编译输入**：CMake PCH 会缓存（T5）。任何 ABI 变更后的本地验证，第一件事是确认 PCH 被重建。
4. **一次就绿 ≠ 一次写对**：本批新增的 6 个维度里 5 个首轮就绿（含最复杂的 op 15），但**红灯的那几个恰好是最容易藏 bug 的地方**（共享字节的归属、跨进程可比的锚）。
5. **删除时机由编译器决定，不由计划决定**（I9）：计划把「删 legacy」排在 P4，实际 P3 就必须删 —— 计划应记录这种偏差，而不是让计划与代码分叉。

