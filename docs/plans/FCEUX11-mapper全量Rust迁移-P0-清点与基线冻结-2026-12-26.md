# FCEUX11 — mapper 全量 Rust 迁移 · P0 清点与基线冻结（交付物）

> **状态：P0 完成（r1）· 未改任何产品源码 / 注册表 / 版本号 / web**
> 计划主线：`docs/plans/FCEUX11-mapper全量Rust迁移-构建计划-2026-12-26.md`（r4，Q1–Q9 已裁决）
> 本文件是 P0 的**交付物与取证档案**，按主计划 §四「P0 · 清点、锚盘点与基线冻结」逐项交付。
> 记录日期：2026-12-26 · 基线：`main` @ `c088cc2`（v2.1.5 树内，产品源码基点 `4c9d467`）
> 清点脚本：`scripts/mapper_audit/mapper_legacy_audit.py`（探针脚本，只读源码）
> 逐板矩阵全文：`docs/plans/FCEUX11-mapper全量Rust迁移-P0-逐板矩阵.md`（245 行，200 个已注册 legacy Init 的逐条矩阵 + 锚覆盖）
>
> **P0 允许改动**：文档与探针脚本。**P0 必须为空**：源码 / 注册表 / 版本号 / web。
> 实测确认：本轮新增文件仅 `scripts/mapper_audit/**`（脚本 + 说明）与 `docs/plans/**`（本文件 + 逐板矩阵），
> `git status` 无任何 `src/`、`tests/`、`web/` 改动 ⇒ **P0 出口约束满足**。

---

## 〇、结论摘要

1. **主计划 r3 的 14 项头部读数被逐字复现**（两法交叉 + 外部参照对表，14/14 一致）——
   iNES 235/94/141、UNIF 158/63/95、Init 定义 340/127/213、已注册 legacy 200、未注册 13、
   已注册 legacy 板文件 141 / 22,562 行。
2. **主计划 §1.3 留下的唯一开口已闭合**：35 个 CPU 级 IRQ 钩子的**本地调用链全部展开复核**，
   **35/35 纯净**（无 `CartBR` / `CartBW` / `Page[]` / `setprg` / `setchr` / `setmirror` / `PPU[]` / `Wave[]`），
   含计划点名的三个例外（`90:CPUWrap→ClockCounter→CCL`、`bandai:BarcodeIRQHook`、
   `vrc6:set_map_irq_hook(nullptr)`）。⇒ **C1「每指令 tick」是唯一 parity-safe 形态，且语义可完全迁 Rust**，
   P2 的性能实测是唯一剩余的阻塞项。
3. **档位定案（分母 = 141 个已注册 legacy 板文件）**：**A 76 · B 21 · C 44**。
   与主计划 r3 的粗筛「83 个档 A」差 −7：15 个板因 `FCEU_CheatAddRAM`（G8 · CheatRam 只覆盖 WRAM）由 A 降 B，
   8 个「仅 hblank」板因框架已有 `EVENT_HBLANK` 而计入 A（详见 §三）。
4. **容量需求表结论（Q3 的前置）**：handler id 需求上限 **11**（`sachen`）⇒ 已用 101 + 11 = 112 ≤ 255
   ⇒ **`aux` 不扩宽**；cells 需求上限 **23**（`sachen` 21 + 2 固定槽）≤ 24 ⇒ **不扩容，但只剩 1 格余量**；
   上电路径 plan op 估算上限 **6**（`rt-01`）≤ 32 ⇒ **不扩容**。
5. **锚缺口是当前最大的风险面**：141 个 legacy 板文件里 **64 个（45%）无任何金标**；
   5 个扩展音频 legacy 板里只有 `vrc6` 有音频锚（`69` / `mmc5` / `n106` / `vrc7` 全缺）；
   95 条 UNIF 注册条目**全仓 0 个 `.unf` 夹具** ⇒ 零锚。⇒ **Q4「无锚板不得迁」⇒ 这 64 个板必须先补锚再迁**。
6. **主计划 §1.2 有三条事实底座已过时**（详见 §八）：legacy 侧的 `public Cart` 子类不再是 0（实测 78/141 个文件用新式
   `MapperEntry` + Cart 工厂）、EEPROM 的 24C0x 只在 `bandai` 一个文件（不是 2 个）、`GameHBIRQHook` 的「14」
   必须写清「只认安装点、不认注释与未注册板」的口径。
7. **本轮未做**：未构建任何新的产品代码（仅重跑既有构建），未改 ABI，未迁任何板，未 push / 未 tag。
   P1 的开工前提已全部具备，唯一需要业主拍板的是 §九 的两条。

---

## 一、P0-⑥ · 基线冻结读数（实测）

> 机器：本机 Windows + VS 18 Community（`D:\Program Files\Microsoft Visual Studio\18\Community`）
> 构建系统：Ninja（`cmake --build build --config Release`）· 全部命令的完整输出存 `build/p0_*.log`

| 门禁 | 命令 | 读数 | 退出码 |
|---|---|---|---:|
| 全量构建（Release） | `cmake --build build --config Release` | 74 个目标重链完成 | **0** |
| NES 零回归 | `ctest --test-dir build -j 4 -LE perf` | **71 / 71 全绿**（90.23 s） | **0** |
| 许可证头 | `python scripts/license_headers/check.py` | scanned **680** · whitelist **58** · 逐文件 OK | **0** |
| mapper crate 锁测试 | `cargo test -p fceux11-mapper --lib` | **197 / 0** | **0** |
| f11qa crate 锁测试 | `cargo test -p f11qa` | **184 / 0**（lib）+ **15 / 0**（集成 5+6+4）= 199 | **0** |

> ⚠️ 本机 `python` 是 Microsoft Store 存根（`python --version` 报 9009），
> 实测可用解释器在 `C:\Users\ikrx2\AppData\Local\Programs\Python\Python314\python.exe`。
> 跑 P0 脚本与许可证门禁必须用这个绝对路径，否则会被存根静默吃掉。

### 锚资产盘点（数量口径）

| 资产 | 数量 | 备注 |
|---|---:|---|
| `tests/fixtures/golden_mapper/*.bin` | **154** | 与 `mapper_*.nes` 夹具一一对应 |
| byte-diff case（`f11qa/src/runner/mapper_byte_diff.rs`） | **176 条 / 159 唯一名** | Rust 侧 `assert_eq!(mapper_cases().len(), 176)`；17 个 MMC3-pirate 名重复出现（源码注释自陈） |
| byte-diff 有 case 无 golden | **5** | `mapper27` / `mapper30` / `mapper31` / `mapper35` / `mapper178` ⇒ 即「skip」面 |
| `golden_savestate_hashes.json` | **12 板** | nrom / mmc1 / uxrom / cnrom / mmc3 / mmc5 / axrom / colordreams / gnrom / vrc2and4 / vrc6 / nestest |
| `golden_wav/`（LQ） | **4 板** | apusq / mmc1 / nrom / vrc6 |
| `golden_wav_hq/`（HQ） | **4 板** | 同上（另有 `.pcm32`） |
| 冻结指纹 | **4 套** | `golden_mapper0_fingerprint.json` · `golden_mapper_latch_fingerprint.json`（40 例）· `golden_addrlatch_fingerprint.txt`（18 板）· `golden_extmmc3_fingerprint.txt`（32 板） |
| `.unf` 夹具 | **0** | 仓内一个都没有 ⇒ 95 条 UNIF 注册条目零锚 |

---

## 二、清点方法与口径（P0 的可信度来源）

### 2.1 口径写死（写进脚本，便于反查）

| 口径 | 定义 | 踩过的坑 |
|---|---|---|
| **严格 Init 定义** | 形参表里含 `CartInfo`、且紧跟 `{` 的 `void <name>Init(...)` 定义 | 声明（`;` 结尾）不算 —— r2 把 mapper 406 误判成 legacy 的根因（`registry.cpp` 的声明遮蔽了 `mapper_mmc3_rust.cpp` 的定义） |
| **引擎侧 Init 排除** | `FDSInit` / `FCEUPPU_Init` / `X6502_Init` 三个 | 全仓 `*Init` 定义 343 − 3 = **340**（与主计划一致） |
| **多参形参也算** | `GenMMC1Init(info, prg, chr, wram, bram)` / `GenMMC5_Init(info, wsize, battery)` | 早期版本只认单参 ⇒ 漏 7 个定义（5 个 NSF + 2 个 Gen）⇒ 读数 335 而非 340 |
| **注册表解析先剥注释** | `ines_bmap.h` 剥注释后 **236** 数据行（含 sentinel `{"",0,NULL}`）⇒ 235 | 未剥时 272 行（37 行是被注掉的条目）⇒ 读数虚高 36 |
| **Rust / legacy 判定** | Rust 实现文件（`mapper0_rust.cpp` / `mapper_latch_rust.cpp` / `mapper_addrlatch_rust.cpp` / `mapper_mmc3_rust.cpp`）内的定义 ⇒ Rust；函数体是 `*RustInit(` 蹦床 ⇒ Rust；其余 ⇒ legacy | ⚠️ **不可用「函数体出现 `fceu11::`」判 Rust** —— `90.cpp` / `n106.cpp` 读 `fceu11::g_bus.chr_ptr()` 做 `setntamem`，仍是纯 legacy 板（早期版本因此把 UNIF 面多判了 3 个 Rust） |
| **安装 ≠ 出现** | `GameHBIRQHook` / `GameHBIRQHook2` / `set_map_irq_hook` / `PPU_hook` / `GameExpSound` 只认赋值或调用点 | `mmc5.cpp:970` 是注释；`__dummy_mapper.cpp` 装的是**未注册**的 `MapperNNN`；`GameExpSound` 是结构体 ⇒ 真实写法是 `GameExpSound.Fill = …`（成员赋值） |
| **行数** | `len(raw.splitlines())` | 早期用 `count("\n")+1` ⇒ 141 个文件多算 140 行（虚高 ⇒ 22,702） |

### 2.2 两法交叉（R12 要求的「清点脚本自身出错」防线）

- **法一 · 注册表驱动**：从 `ines_bmap.h` / `unif_bmap.h` 两张表出发，解析符号 → 严格定义 → 判定后端 ⇒ 产出「面级」计数。
- **法二 · 定义驱动**：全仓枚举严格定义，按函数体独立判定后端 ⇒ 产出「符号级」集合。
- **交叉判据**：两法的 legacy 符号集合必须逐字相等；「定义集合 − 注册集合」必须恰好等于未注册 legacy 集合。
- **实跑结果**：悬空符号 **0** · 重复定义 **0** · 交叉问题 **无**。

### 2.3 变异体自检（R12：改一条数据必须让统计变红）

`python scripts/mapper_audit/mapper_legacy_audit.py --self-test` —— **6 条变异体 / 6 条全绿**：

| 变异体 | 注入点 | 预期红点 | 实测 |
|---|---|---|---|
| **M1** | 同一符号先声明后定义（复刻 r2 的 mapper 406 场景） | 只认定义，声明不算 | PASS |
| **M2** | 删一条已注册 legacy iNES 条目 | 面级 total −1 / legacy −1 | PASS |
| **M3** | 把一个已注册 legacy 符号改判为 Rust | 面级 legacy 计数下降 | PASS |
| **M4** | 把 `set_map_irq_hook` 写进注释 | 不算安装点 | PASS |
| **M4b** | 真实安装点 | 认出钩子名 | PASS |
| **M5** | 取一个带 CPU tick 的样本文件 | 该文件 tick 形态非空 | PASS |
| **M6** | 脚本读数 vs 主计划 r3 参照读数 | 14 项全一致 | PASS |

> 纪律 3 的推论（AGENTS.md）：「通过原因和断言名字不是同一条路径」的测试无效。
> M2/M3 是**数据敏感性**变异体（证明统计真的跟着数据走，不是写死的常量）；
> M1/M4 是**口径回归**变异体（证明 r1/r2 的两个历史错误不会复发）。

---

## 三、P0-① ② · 逐板矩阵与档位定案

### 3.1 矩阵口径

- 分母 = **已注册 legacy Init**：**200 个符号**（iNES + UNIF 两面去重）⇒ **236 条注册条目**（iNES 141 + UNIF 95）。
- 逐条矩阵（200 符号 / 236 条目 × 13 个维度）见 `docs/plans/FCEUX11-mapper全量Rust迁移-P0-逐板矩阵.md`。
- 维度：面 · 键（iNES 号 / UNIF 板名）· Init · 板文件 · 档 · IRQ 形态 · **钩子纯净度** · 音频芯片 · 外设 ·
  handler 需求 · cells 需求 · plan op 估算 · **锚覆盖**。

### 3.2 档位定案（文件级，分母 = 141 个已注册 legacy 板文件）

| 档 | 定义 | 文件数 | 说明 |
|---|---|---:|---|
| **A** | 只用现有已实装 op + 现有 2 种事件 + cells 即可表达 | **76** | 其中 **8** 个带 hblank 钩子（框架已有 `EVENT_HBLANK` + `HookHolder.hb` 槽）⇒ 实现上不需扩容，但按主计划 §四 的排期属「hblank 波」 |
| **B** | 需框架扩容（不动不变式） | **21** | 15 个因 `FCEU_CheatAddRAM`（G8）从粗筛 A 降级；另含 `setmirrorw`（op 9，2 文件：`sachen` / `ks7037`） |
| **C** | 需架构裁决（C1 / C2 / C3 / C4） | **44** | 见 §3.4 |

> **与主计划 r3 粗筛「83 个档 A」的差额已逐条核销**：83 − 15（降 B）+ 8（hblank 板计入 A）= **76**。
> 粗筛的 20 个「硬特征」名单含 `yoko`（因 EEPROM 归因，见 §八）与 `inx007t`（`SetupCartMirroring`）——
> 档位以本矩阵为准，粗筛名单不再沿用。

### 3.3 IRQ 形态（文件级，分母 = 141）

| 形态 | 文件数 | 说明 |
|---|---:|---|
| CPU 级 tick（每指令一次） | **35** | 与主计划一致；**35/35 钩子纯净** |
| 仅 hblank（`GameHBIRQHook` 安装点） | **11** | 与主计划一致（口径：只认安装点） |
| 无 IRQ 钩子 | **95** | 与主计划一致 |
| 第二 hook 槽（`GameHBIRQHook2`） | **1** | 仅 `90`（`SLWrap`，每扫描线一次） |
| `PPU_hook` | **6** | 80 / 90 / 96 / coolgirl / dance2000 / mmc2and4 |
| 扩展音频 | **5** | 69（AY）· mmc5 · n106 · vrc6 · vrc7（OPLL） |

### 3.4 C 档的四类分布（文件级）

| 类 | 含义 | 文件数（部分重叠） |
|---|---|---:|
| **C1** | CPU 级 tick 钩子（每指令入口） | 35 |
| **C2** | 扩展音频（Rust 侧需采样入口） | 5 |
| **C3** | PPU 全地址事件 / 第二 hook 槽 | 7（6 + `90` 的 hook2） |
| **C4** | 运行期 chip / 外设 / NT 映射 | 约 12（`SetupCartMirroring` 6 · `setntamem`/NT 3 · `PRGIsRAM` 直接访问 1 · Flash/CFI 3 · EEPROM/条码 1） |

### 3.5 CPU 钩子纯净度（关闭主计划 §1.3 的开口）

**35 个 CPU tick 板文件的本地调用链全部展开，纯净度 35/35**（0 个触碰总线 / PPU）。
脚本判据 = 钩子函数体 ∪ 其**同文件内**的传递闭包，命中任一总线/PPU 标记即判 impure。

人工复核的三个「例外」（计划点名）：

| 例外 | 链条 | 结论 |
|---|---|---|
| `90` | `CPUWrap` → `ClockCounter` → `CCL` | **纯净**：`CCL` 只做计数 + `X6502_IRQBegin(FCEU_IQEXT)`（`src/boards/90.cpp:331-395`） |
| `bandai` | `BarcodeIRQHook` → `BandaiIRQHook` | **纯净**：条码是外设状态机（`BarcodeCycleCount` / `BarcodeData`），不碰总线 / PPU（`bandai.cpp:303-312, 573-590`） |
| `vrc6` | `set_map_irq_hook(nullptr)` | **清钩子**，非钩子体（`vrc6.cpp:481`） |

> ⚠️ 这一条是 **C1 的成立前提**：只要钩子链纯净，「Rust 只做纯计数 + IRQ 掩码」的 tick 入口
> 就与 legacy 语义等价，parity 由「每指令一次、参数是刚执行指令的周期数」保证。
> 剩余风险只有**性能**（P2 实测 ≤ +2%，阻塞项）与**不变式**（Q9 已裁决 + G13 守卫）。

---

## 四、P0-③ · 容量需求表（Q3 的前置结论）

### 4.1 框架现状 vs 需求

| 维度 | 框架现状 | 单板需求上限 | 需求最高的板 | 结论 |
|---|---|---:|---|---|
| handler id | 已用 **0..101** · 硬上限 255（`aux: u8`） | **11** | `sachen`（11）· `90`（10）· `68`（9）· `n106`（8） | **不扩宽 `aux`**：101 + 11 = 112 ≤ 255 ⇒ ABI rev 6 不动 `aux` 布局 |
| cells | `MAX_CELLS = 24` · 固定槽 2（`latche` / `dipswitch`） | **23** | `sachen`（21 状态 + 2）· `unrom512`（10）· `mmc1`（8）· `mmc5`（8） | **不扩容，但只剩 1 格余量** ⇒ `sachen` 若再加一个状态标签即溢出 |
| plan ops | `MAX_PLAN_OPS = 32` | **6**（上电路径口径） | `rt-01`（6）· `malee` / `sachen` / `transformer`（4） | **不扩容** |

> **plan op 的口径修正**：主计划 §2.5 提到「已迁最坏实测 30」是**单次 plan 的 op 数**，
> 而 P0 要估的是「一个板在上电路径上要发多少条 op」。若按**全文件** `setprg/setchr` 计数会虚高到 49
> （`sachen`），按**上电路径**（Init + `info->Power` / `info->Reset` 指向的函数）计数则为 4。
> 写处理器里的运行时映射是「每次事件产一条小 plan」，不占 power 期预算。
> ⇒ **P1 无需扩容 `MAX_PLAN_OPS`**，但 P3 逐板迁移时必须复核「上电路径 op 数」。

### 4.2 op 缺口（G5/G6/G7）在 141 个 legacy 文件上的分布

| 缺口 | 机制 | 命中文件 | 说明 |
|---|---|---:|---|
| **G5** op 9 `SetMirrorW` | 声明但执行器直接拒绝（`mapper_rust_exec.cpp:269-271`） | **2** | `sachen` · `ks7037` ⇒ **须显式推翻历史裁决**（§八.4） |
| **G6** op 10 `SetNtaMem` | 同上（`:273-275`） | **3** | `90` · `cheapocabra` · `n106` |
| **G8** `CheatRam` 只覆盖 WRAM | 45 文件用 `FCEU_CheatAddRAM` | **21（仅 B 特征）** | 绝大多数只声明 `$6000` WRAM 段 ⇒ 扩到任意 cell 即可 |
| **G10** cells 24 | 单文件最多 21 个 `AddExState` | **1**（`sachen`） | 需求 23 ≤ 24，但余量只有 1 |
| **G9** handler id 101/255 | 剩余空间 154 | **0**（需求上限 11） | ⇒ **不扩宽** |
| **G11** plan 32 | 上电路径需求 ≤ 6 | **0** | ⇒ **不扩容** |
---

## 五、P0-④ · 锚盘点与缺口清单

### 5.1 存量锚的种类与归属

| 锚种类 | 现状 | 覆盖的板 |
|---|---|---|
| byte-diff 冻结指纹（`golden_mapper/<name>.bin`） | 154 个 bin / 159 个唯一 case 名 | 已迁族（nrom / latch / addrlatch / mmc3 / 外部 MMC3）+ 一部分 legacy 板 |
| 族级冻结指纹 | 4 套 | `golden_mapper0_fingerprint.json`（mapper 0）· `golden_mapper_latch_fingerprint.json`（40 例）· `golden_addrlatch_fingerprint.txt`（18 板）· `golden_extmmc3_fingerprint.txt`（32 板）⇒ **全部属于已迁族** |
| 手抄 op 级期望表 | **legacy 族 0 条** | 已迁族的等价物在 Rust crate 内（`the_p3_boards_map_exactly_as_the_legacy_sync_bodies_do` · `the_eight_write_windows_match_the_legacy_init_calls` · `the_five_ones_init_boards_are_the_ones_legacy_passes_zero_neg_one_for` 等）⇒ **legacy 族一条都没有** |
| 存档金标（`golden_savestate_hashes.json`） | 12 板 | nrom / mmc1 / uxrom / cnrom / mmc3 / mmc5 / axrom / colordreams / gnrom / vrc2and4 / vrc6 / nestest |
| 音频金标（`golden_wav` / `golden_wav_hq`） | 4 板 × 2 档 | apusq（基准）· mmc1 · nrom · vrc6 |

### 5.2 legacy 族的锚缺口（**Q4「无锚板不得迁」的直接后果**）

| 分母 | 有锚 | **无锚** | 缺口率 |
|---|---:|---:|---:|
| 141 个已注册 legacy 板文件 | **77** | **64** | **45 %** |

**64 个无锚的 legacy 板文件**（P3 入批前必须先补锚）：

```
09-034a  12in1   222     225     228     230     232     234     235
244      246     252     253     354     3d-block 471    80013-B 8157
ac-08    ax5705  bb      bmc13in1jy110 bmc42in1r bmc64in1nr bmc70in1
bonza    bs-5    cityfighter coolgirl dance2000 datalatch dream  edu2000
eh8813a  famicombox fns  ghostbusters63in1 gs-2004 gs-2013 hp898f
inx007t  ks7010  ks7012  ks7013  ks7016  ks7017  ks7030  ks7031  ks7037
ks7057   le05    lh53    malee   mmc2and4 n625092 novel  onebus  pec-586
rt-01    sb-2000 t-262   tf-1201 transformer vrc5
```

### 5.3 音频锚缺口（C2 的专属缺口）

5 个扩展音频 legacy 板里 **只有 `vrc6` 有音频金标**：

| 板 | 音频芯片 | 音频锚 | 备注 |
|---|---|---|---|
| `69` | AY-8910（`GameExpSound.Fill/HiFill/RChange`） | **缺** | LQ / HQ 都要补 |
| `mmc5` | MMC5 音频（`Fill/HiFill/RChange/HiSync`） | **缺** | — |
| `n106` | Namco 106（`Fill/HiFill/HiSync/RChange`） | **缺** | — |
| `vrc6` | VRC6（`Fill/HiFill/HiSync/Kill/RChange`） | **有**（`golden_wav/vrc6.wav` + `golden_wav_hq/vrc6.*`） | — |
| `vrc7` | VRC7 + OPLL（`emu2413.c`） | **缺** | 且 OPLL 合成按 Q2/Q8 留 C++（状态迁 Rust）⇒ 锚须覆盖「Rust 状态 + C++ 合成」的组合 |

> ⚠️ 纪律 13：音频金标必须**断言捕获内容非空**。存量 `golden_wav` 的 4 个板是 `apusq`/`mmc1`/`nrom`/`vrc6`
> —— 补锚时必须同时断言「样本非静音」，否则新板会退化成哑弹（历史上 `apu_wav_hq_diff_test` 就踩过全零 golden）。

### 5.4 UNIF 面：零锚

- 95 条 legacy UNIF 注册条目（板名 95 个）**一个 `.unf` 夹具都没有**（全仓 0 个 `.unf`）。
- 已迁族的 UNIF 板（`190in1` / `43272` / `G-146` / `NTD-03` / MMC3 sentinel 306–316）靠**族级冻结指纹**覆盖，
  那套指纹是「另起进程重放」的产物，**没有 iNES 夹具**。
- ⇒ **UNIF legacy 板的锚策略必须先定**（§九 裁决项 2）：要么补 `.unf` 夹具，要么按「Rust↔legacy 同进程对照」
  的方式补族级指纹（外部 MMC3 计划的 `golden_extmmc3_fingerprint.txt` 就是这条路，成本可控）。

---

## 六、P0-⑤ · 计数同步清单

> 含义：这些位置有**写死的名单或计数**，每迁走一块板都必须同步；漏同步 ⇒ 门禁「看起来绿、实际没跑」。

| # | 位置 | 写死的东西 | 当前值 | 何时必须同步 | 现有守卫 |
|---|---|---|---:|---|---|
| 1 | `tests/f11qa/boards/mapper_load_test.cpp` | `tests[]`（夹具 + 期望 mapper） | **10** | 迁板导致该夹具行为变化时 | A1-S1 动态扫描注册表（**无写死名单** ✔） |
| 2 | 同上 | `kUnregisteredBoardPowerMappers[]`（A1 名单） | **43** | **每迁走一块未注册板 ⇒ −1** | A1-S2 逐个实跑 + A1-S3 执行锚 + A1-S4 反向对照 |
| 3 | `tests/f11qa/boards/unif_load_test.cpp` | UNIF 板 case 表 | **6 板 / 54 断言** | 迁 UNIF 板时 | 逐 case 断言 |
| 4 | `tests/f11qa/boards/mapper_handler_table_test.cpp` | `kReads[]` / `kWrites[]` handler 表 | **5 / 1** | 新增/变更 handler id 时 | 「未知 handler id 必须被拒」两条反向断言 |
| 5 | `src/rust/crates/f11qa/src/runner/mapper_byte_diff.rs` | case 表 + `assert_eq!(mapper_cases().len(), 176)` | **176 / 159 唯一名** | 补锚 ⇒ +1 条 case +1 个 bin | 冻结 bin 逐字节比对 |
| 6 | `tests/tests.json` | F11QA 用例清单 | **123**（mapper 相关 **14**） | 生成器改动时 | `scripts/phase2_build_tests_json.py`（历史教训：121/122/123 曾只存在于产物 ⇒ 重跑生成器会静默丢掉） |
| 7 | `tests/fixtures/golden_mapper/*.bin` | 冻结指纹文件 | **154** | 补锚 ⇒ +1 | byte-diff 逐字节 |
| 8 | `tests/fixtures/golden_savestate_hashes.json` | 存档金标 | **12 板** | 迁板改变状态体时 | `golden_savestate_test` |
| 9 | `tests/fixtures/golden_wav/` · `golden_wav_hq/` | 音频金标 | **4 板 × 2 档** | 迁音频板时 | `apu_wav_diff_test` / `apu_wav_hq_diff_test` |
| 10 | `scripts/license_headers/check.py` + `third_party_whitelist.json` | 许可证头 / 白名单 | scanned **680** / 白名单 **58** | 新增或删除源文件时 | 逐文件点名 |

> 名单 2（A1 名单 43）是**迁移进度的权威刻度**：前三个 mapper 计划依次把它从 62 → 48 → 43。
> 全量迁移完成后它应降到 **0**（每块板都拿到 Rust board code ⇒ 不再是「未注册板」）。

---

## 七、P0-⑦ · 口径核定

### 7.1 `mapper 218` —— `datalatch.cpp` 里的 legacy 岛（**计入全量，档 C**）

- 实测位置：`src/boards/datalatch.cpp:222-245`（`Mapper218_Init` + `Mapper218_Power`）。
- 事实：该文件其余 30 个 Init 已是 `fceu11::LatchRustInit(info, N)` 蹦床，**只有 218 是纯 legacy**：
  `SetupCartMirroring(mirrorings[info->mirrorAs2Bits],1,nullptr)` + `VPageR[i] = &NTARAM[...]` 的 NT 映射 +
  `PPUCHRRAM = 0xFF`。
- **口径判定（Q1 明确点名）**：**计入「全量」范围**，档位 **C**（`C4-mirroring` + `C4-nt-map`）。
- 处置建议：**随 latch 族的收尾单独迁**（它是 latch 族唯一遗留 ⇒ 迁完即可让「datalatch 整族清零」的历史口径真正成立）。
  ⚠️ 迁它必须**同时**实装 op 10 `SetNtaMem`（G6）与运行期镜像（G7/C4）⇒ **不能在 P1 之前迁**。
- 已有锚：`fixtures/mapper_mapper218.nes` + `mapper_load_test` 的 `check_mapper218_chr_mapping`（无 byte-diff golden）。

### 7.2 `116.cpp` —— 已是新式 `MapperEntry` + `Mapper116Cart`（**计入全量，档 A**）

- 实测：`src/boards/116.cpp:339` `MapperEntry{116, "MMC1/MMC3/VRC PIRATE", &UNLSL12_Init, [](Bus& bus){ return std::make_unique<Mapper116Cart>(bus); }}`
  —— 板级 `on_power` 在外部 MMC3 计划 r12 已迁回本文件（legacy MMC3 内核已于 r13 删除）。
- **它与其它 legacy 板形态不同**：MMC3 家族的内核已是 Rust，**只有这块板的板身是 C++**。
- **口径判定**：**计入「全量」**（Q1 已点名），档位 **A**（无 IRQ 钩子、无硬特征）。
  ⇒ 迁它 = 「Rust MMC3 内核 + Rust 板身」的合并，需按 MMC3 家族的规则写（板码 + profile），
  **建议与 MMC3 家族同批**，不要在「legacy 通用波」里单独处理。

### 7.3 13 个未注册 legacy Init —— **Q1 的「单列」口径维持，清单逐字一致**

实测清单与主计划 §1.1 **逐字一致**：

```
GenMMC1Init      GenMMC5_Init     Mapper176_Init     MapperNNN_Init
NSFAY_Init       NSFMMC5_Init     NSFN106_Init       NSFVRC6_Init
NSFVRC7_Init     SFROM_Init       SHROM_Init         SL2ROM_Init
VRC24_Init
```

- 归属文件：`mmc1.cpp`（GenMMC1Init）· `mmc5.cpp`（GenMMC5_Init / NSFMMC5_Init）· `inlnsf.cpp`（5 个 NSF）·
  `176.cpp`（Mapper176_Init）· `__dummy_mapper.cpp`（MapperNNN_Init）· `sf/sh/sl2/vrc24` 在各自文件。
- **只有 2 个文件是「仅未注册」**：`176.cpp` 与 `__dummy_mapper.cpp` ⇒ 这两个文件**不在** 141 个已注册 legacy 板文件里。
- 口径处置（Q1 已裁决「注册表全覆盖 + 13 个单列」）：**不纳入迁移批次**，但在 P-final 的「legacy 清零」时
  必须显式处置（删除 / 登记为不可迁 / 纳入），否则 legacy 目录清不干净。

### 7.4 顺带核定：**legacy 侧的注册形态不再统一**（⇒ 主计划 §1.2 需更正）

| 形态 | 文件数（141 个已注册 legacy） | 典型 |
|---|---:|---|
| **新式** `MapperEntry{n, name, &Init, factory}` + Cart 子类 | **78** | `datalatch`（31）· `sachen`（14）· `vrc2and4`（4）· `01-222`（3）· `164`（3）· 其余各 1–2 |
| **老式** `CartInfo` + `info->Power` | **63** | `90.cpp` · `mmc5.cpp` · `vrc6.cpp` · `n106.cpp` 等 |

⇒ 主计划 §1.2 写的「**`public Cart` 子类 = 0**（legacy 侧）」与「**legacy 板全是老式 `CartInfo` + handler 形态**」
**两条都已不成立**（见 §八）。迁移时这两类板要写不同的 Rust 落法（前者要保留板级工厂语义）。

---

## 八、与主计划 r3 的核对结果 · 三处事实底座更正

### 8.1 头部读数核对（外部参照 = 主计划 r3 终值）

| 项 | 主计划 r3 | P0 实测 | 结论 |
|---|---:|---:|---|
| iNES 注册条目 | 235 | **235** | 一致 |
| iNES Rust / legacy | 94 / 141 | **94 / 141** | 一致 |
| UNIF 注册条目 | 158 | **158** | 一致 |
| UNIF Rust / legacy | 63 / 95 | **63 / 95** | 一致 |
| `*Init` 定义总数 | 340 | **340** | 一致 |
| 其中 Rust / legacy | 127 / 213 | **127 / 213** | 一致 |
| 已注册 legacy Init | 200 | **200** | 一致 |
| 未注册 legacy Init | 13 | **13** | 一致 |
| 已注册 legacy 板文件 | 141 | **141** | 一致 |
| 已注册 legacy 代码量 | 22 562 行 | **22 562 行** | 一致 |
| CPU tick 板文件 | 35 | **35** | 一致 |
| hblank 安装板文件 | 14（其中 11 无 tick） | **14 / 11** | 一致 |
| `GameHBIRQHook2` 板文件 | 1 | **1** | 一致 |
| `PPU_hook` 板文件 | 6 | **6** | 一致 |

### 8.2 更正一：`public Cart` 子类不再是 0（**主计划 §1.2 / §附录 A 的硬特征表都受影响**）

- **原读数**：「`public Cart` 子类 = **0**（legacy 侧）」、「legacy 板全是老式 `CartInfo` + handler 形态」。
- **实测**：**78 / 141** 个已注册 legacy 板文件已用新式 `MapperEntry` + Cart 工厂（`make_unique<XxxCart>`）；
  仅 **63** 个仍是老式。⇒ 这 78 个板的 Rust 落法不能照抄「老式 legacy 板」的模板。
- **影响**：主计划 §2.2 G13「板级数据表硬编码 C++」与 §附录 A 的「硬特征文件 20」名单都隐含「legacy 侧形态统一」的假设；
  P2 试点选板时应避免只按「档」挑，还要看**注册形态**。

### 8.3 更正二：EEPROM（24C0x）只有 **1** 个 legacy 文件，不是 2

- **原读数**：「EEPROM（24C0x）/ 条码 **2 / 1** 文件 | 代表：bandai / yoko；bandai」。
- **实测**：全仓 `24C0` / `x24c0` / `X24C0X` **只出现在 `src/boards/bandai.cpp`**（26 处）；
  `yoko.cpp` 里**没有任何 EEPROM / 条码 / Flash 代码**（只有 `UNLYOKO` / `Mapper83` 的 WRAM + 状态寄存器）。
- **订正**：EEPROM(24C0x) = **1** 文件（`bandai`，与条码同一文件）；`yoko` 不属外设板。
  ⇒ 主计划 §附录 A 的「硬特征文件 20」里的 `yoko` 需按实际重新归因（`yoko` 的 C 档原因是 **C1 CPU tick**）。

### 8.4 更正三：`GameHBIRQHook` 的「14」必须写清口径

- 原始文本出现 `GameHBIRQHook` 的 legacy 文件数是 **16**（含 `mmc5.cpp:970` 的**注释**、
  `__dummy_mapper.cpp` 的**未注册** `MapperNNN`、以及 `471.cpp` 的 `#include` 注释）。
- 口径：**只认赋值安装点** ⇒ 实测安装 **14** 个已注册板文件（另有 `hook2` 1 个、未注册 1 个）。
  **P0 复核通过，但主计划应补写这条口径**，否则下次清点还会踩同一个坑。

### 8.5 更正四：`op 9` / `op 10` 的命中面（与主计划一致，仅补口径）

G5（op 9 `SetMirrorW`）= **2** 文件（`sachen` · `ks7037`）；G6（op 10 `SetNtaMem`）= **3** 文件（`90` · `cheapocabra` · `n106`）。
与主计划 §2.2 一致 ✅。**但**：op 9 / op 10 的历史裁决是「保持拒绝 + 登记为未实现能力」，
本计划 P1 要实装 ⇒ **必须显式推翻该裁决并单独评审**（主计划 §八.4 的要求，此处再次确认触发条件已满足）。

---

## 九、需要业主裁决的三项（P1 开工前）

| # | 事项 | 背景 | 选项 |
|---|---|---|---|
| **1** | **64 个无锚 legacy 板的补锚策略** | Q4 是硬前置：「无锚板不得迁」。45% 的 legacy 板无任何金标，补锚工作量决定 P3 的批次规模 | **A（推荐）**：先迁 77 个有锚板（覆盖 55% 文件面），64 个无锚板按族分批补锚后迁 —— 工期可控且每批都有独立门禁<br>**B**：先补全部 64 个板的 byte-diff 冻结指纹再迁 —— 锚最完整，但一次性工作量最大<br>**C**：全量补锚含 UNIF `.unf` 夹具（95 条）⇒ 工作量与收益失衡 |
| **2** | **UNIF 95 条零锚的 parity 手段** | 全仓 0 个 `.unf` 夹具 | **A（推荐）**：照外部 MMC3 计划的做法 —— 造「Rust ↔ legacy 同进程对照」的族级冻结指纹（另起进程重放），成本可控且已验证可行<br>**B**：造 `.unf` 夹具走 iNES 同款 byte-diff 路径 —— 成本高、收益相同 |
| **3** | **op 9 / op 10 实装 = 推翻历史裁决的评审形式** | 主计划 §八.4 要求「显式推翻 + 单独评审」 | **A（推荐）**：P1 里做单独提交 + 单独评审记录（沿用 addrlatch 计划「P1-b 108」式的分步提交）<br>**B**：推迟到 P2 之后 |

> 另记（不需裁决，但需登记）：`sachen` 的 cells 需求 23 / 上限 24，**只剩 1 格余量**；
> P3 若要给 `sachen` 加状态标签，必须先扩 `MAX_CELLS`（Q3 说「cells 按需求表一次上调」⇒ 建议届时一次调到 32）。

---

## 十、变更记录

| 轮次 | 日期 | 内容 |
|---|---|---|
| **r1** | **2026-12-26** | **P0 完成。** ① 基线冻结（构建 EXIT=0 · `ctest -LE perf` **71/71** · license **680/58** · mapper crate **197/0** · f11qa **199/0**）；② 清点脚本 `scripts/mapper_audit/mapper_legacy_audit.py` 落地（两法交叉 + 6 条变异体自检全绿），主计划 r3 的 **14 项头部读数逐字复现**；③ 逐板矩阵（**200** 个已注册 legacy Init / **236** 条注册条目 × 13 维度）落 `docs/plans/FCEUX11-mapper全量Rust迁移-P0-逐板矩阵.md`；④ **档位定案**：文件级 **A 76 · B 21 · C 44**（与粗筛 83 的 −7 已逐条核销）；⑤ 容量需求表：handler **11** ⇒ **`aux` 不扩宽**、cells **23** ≤ 24、plan **6** ≤ 32 ⇒ **均不扩容**；⑥ **锚缺口**：141 个 legacy 板文件里 **64 个无锚**、5 个音频板只有 `vrc6` 有锚、UNIF 零 `.unf` 夹具；⑦ 计数同步清单 10 项；⑧ 口径核定：`mapper 218` 计入全量（档 C）、`116.cpp` 计入全量（档 A，建议与 MMC3 家族同批）、13 个未注册 legacy Init 清单**逐字一致**；⑨ **CPU 钩子调用链 35/35 纯净** ⇒ 关闭主计划 §1.3 的开口；⑩ **主计划 §1.2 三处事实底座更正**（Cart 子类 0 → 78/141 新式注册 · EEPROM 2 → 1 · hblank 口径补写）。**未改任何产品源码 / 注册表 / 版本号 / web；未迁板；未改 ABI；未 push / 未 tag。** |