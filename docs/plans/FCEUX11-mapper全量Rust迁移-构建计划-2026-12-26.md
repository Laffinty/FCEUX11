# FCEUX11 — mapper 全量 Rust 迁移 · 可行性分析与构建计划

> **状态：P0 已完成（r5）· P1-0..P1-5 完成（r6–r12）· P2-0 / D1–D3 完成（r14–r15）· P2 分水岭试点完成（r16：90 与 vrc6 已迁 Rust · ABI rev 7 加性 1 入口 · mmc5 登记不迁）· P3 第 1 批完成（r17：F01/F05/F15/F47/F48 五族迁 Rust · op 24/25 · handler 113..146 · UNIF 67）· P3 第 2 批前置完成（r18：op 26 SetChr2r · 审计锚口径修复 · 协议/族表 r4 · 18 族锚先行基线）· P3-2A 锚先行完成（r19：18 族 / 55 文件 / 42 无锚 · 1758 步 · 14/14 变异 · ctest 91/91）· P3-2B pilot 完成（r20：origF40/F41 · handler 225/226 · ctest 92/92 · mapper 340/0）· **P3 第 3 批迁移完成（r23：origH01..origH12 全部迁 Rust · 主树 ctest 105/105 · mapper 706/0）** · Q1–Q9 已由业主采纳为裁决**
> **P0 交付物**：`docs/plans/FCEUX11-mapper全量Rust迁移-P0-清点与基线冻结-2026-12-26.md`（+ `…-P0-逐板矩阵.md`）—— **r5 已在 §1.2 / §1.3 / §1.5 就地标注三处事实底座更正与一处闭合**；本计划其余内容以 r4 为准。
> **P1-0 交付物**：`docs/plans/FCEUX11-mapper全量Rust迁移-P1-0-ABI定档-2026-12-26.md`（Q3 要求的 rev 6 **单独评审件**）—— **r6 已在 §1.4 就地标注 rev 6 的面表与两处「生成头」坑**。
> 本文件只做「可行性判定 + 架构缺口 + 裁决 + 阶段编排 + 门禁 / 守卫 / 风险」，**不含逐板实现方案**。
> 记录日期：2026-12-26 · 基线：`main` @ `4c9d467`（v2.1.5 树内）
> 本轮**未修改任何源码 / 配置 / ROM**，**未构建**、**未运行任何门禁**、**未 push**。
> **r3 变更**：§一 读数经「r1 → r2 自复核 → 独立复核 agent → r3 终值」三轮收敛（见 §1.6 复核对照表）；修正 r2 因 `registry.cpp` **声明遮蔽定义**导致的 mapper 406 误判；统一 legacy 口径为「**已注册** legacy 板文件」。
> **r4 变更**：Q1–Q9 由业主于 2026-12-26 采纳，「建议裁决」转为**裁决**（§三）；其余内容不变。

---

## 〇、结论（先给判定）

**判定：可行 —— 但真正的分水岭不是音频，而是「每指令一次的 CPU 级 IRQ 钩子」（35 个文件）。**

1. **框架内可迁（档 A）**：**83** 个已注册 legacy 板文件既无 CPU / hblank IRQ 钩子、也无任何「硬特征」——现有「Rust 纯状态机 + 单向 Plan + 事件通道 + N 格状态单元」直接可表达。
2. **需框架扩容但不动不变式（档 B）**：op 9 `SetMirrorW` / op 10 `SetNtaMem` **声明但执行器直接拒绝**；op 22 / 23（运行期 chip 重设）不存在；`CheatRam` 只覆盖 WRAM（45 文件需要）；handler id 已用 **101 / 255**；`MAX_CELLS = 24`；UNIF 板名表仍在 C++。这些是**加性扩容**。
3. **需架构裁决（档 C，四类）**：
   - **C1 · CPU 级 IRQ 钩子（35 文件 / 37 个钩子）**——`x6502.cpp:1075-1080` **每条指令**调用一次 `hook(_tcount)`。**34/37 个钩子体是纯计数 + `X6502_IRQBegin`**（零总线读、零 PPU 触碰）⇒ 语义可完全迁 Rust，但**每指令 FFI 触碰既有不变式「Rust 不进取指与读热路径」**（Q9）。
   - **C2 · 扩展音频（5 文件）**——已有 `fceu11::ExpansionAudio` 抽象 + `EXPSOUND` 适配，**每帧 LQ / HQ 各调用一次**（不是每采样），Rust 只需「写 caller 提供的 buffer」；**例外 VRC7** 依赖 `emu2413.c`（YM2413）+ `FCEUSTATE_INDIRECT "VRC7"` 状态块。
   - **C3 · PPU 事件与第二 hook**——既有 `EVENT_PPU_CHR_READ` 把地址**截断到 `A & 0x1FFF`**（`mapper_mmc3_rust.cpp:558-560`），而 6 个 `PPU_hook` 板多数需要 **nametable 地址（0x2000–0x3FFF）**；`GameHBIRQHook2`（仅 `90`）是**每扫描线一次**（`ppu_rendering.cpp:797`）⇒ 成本与现有 HBlank 同量级。
   - **C4 · 运行期 chip / 外设**——`SetupCartMirroring` / NT 映射、Flash / CFI、EEPROM、条码。
4. **因此**：业主已授权「在规范前提下做架构拓展」⇒ 四类均可落地（§三 Q2 给出逐类落法），**技术路线可行**；但**不得作为单一批次**，且**若某类能力无法在不破坏不变式 / 性能预算内表达，必须显式登记「不迁」**——不允许静默留 legacy 岛却声称「全量」。
5. **量级（r3 终值）**：已注册 legacy 板文件 **141** 个 / **22,562 行**；legacy Init 定义 **213** 个（其中 **200** 个已注册、**13** 个未注册入口）；注册面 iNES **141** 号 + UNIF **95** 板名（Rust 已覆盖 iNES **94** / UNIF **63**）。

---

## 一、事实底座（2026-12-26 只读清点 · r3 终值）

### 1.1 覆盖现状（权威口径：**严格 Init 定义** + 函数体是否调用 Rust 桥）

| 面 | 读数 |
|---|---:|
| `src/ines_bmap.h` 数据行 | 236（含末尾 sentinel `{"",0,NULL}`）⇒ 真实注册 **235** |
| iNES：Rust 后端 / legacy | **94 / 141** |
| `src/unif_bmap.h` 行 | 158 ⇒ Rust **63** / legacy **95** |
| 全仓严格 `*Init` **定义** | 340 ⇒ Rust 后端 **127** / legacy **213** |
| legacy 定义中**已注册** / **未注册** | **200 / 13** |
| **已注册 legacy 板文件** | **141** 个 |
| 已注册 legacy 代码量 | **22,562 行**（含 `datalatch.cpp` 505 行，其中**只有 mapper 218 是 legacy**） |
| 已迁族规模 | nrom 1 · datalatch 30 profile · addrlatch 23 profile · mmc3 **74 board code**（`ALL_BOARD_CODES`，含 UNIF sentinel **306–316** 共 11 个） |

**13 个未注册 legacy Init**（P0 需核定是否纳入「全量」范围）：`GenMMC1Init` · `GenMMC5_Init` · `Mapper176_Init` · `MapperNNN_Init` · `NSFAY_Init` · `NSFMMC5_Init` · `NSFN106_Init` · `NSFVRC6_Init` · `NSFVRC7_Init` · `SFROM_Init` · `SHROM_Init` · `SL2ROM_Init` · `VRC24_Init`。

### 1.2 legacy 耦合面（分母 = 141 个已注册 legacy 板文件，按文件计数）

| 能力 | 文件数 | 代表 / 备注 |
|---|---:|---|
| **CPU 级 IRQ 钩子**（`g_cpu.set_map_irq_hook`） | **35** | 09-034a / 106 / 178 / 18 / 252 / 253 / 3d-block / 40 / 42 / 43 / 50 / 65 / 67 / 69 / 90 / bandai / cityfighter / coolgirl / ffe / fns / ks7017 / ks7032 / lh53 / mmc1 / n106 / onebus / tengen / transformer / vrc2and4 / vrc3 / vrc5 / vrc6 / vrc7 / vrc7p / yoko |
| `GameHBIRQHook` **实际安装** | **14**（其中 11 个无 CPU 钩子） | 116 / 117 / 164 / 183 / 222 / 33 / 471 / 91 / coolgirl / famicombox / onebus / sc-127 / tengen / tf-1201（`mmc5.cpp:970` 只是注释，不计） |
| `GameHBIRQHook2` | 1 | 90（`SLWrap`，每扫描线一次） |
| `PPU_hook` | 6 | 80 / 90 / 96 / coolgirl / dance2000 / mmc2and4 |
| 扩展音频（`GameExpSound` / `EXPSOUND` / `expansion`） | 5 | 69 / mmc5 / n106 / vrc6 / vrc7 |
| NT / 镜像（`setntamem` / `setmirrorw` / `SetupCartMirroring`） | 6 | 90 / cheapocabra / ks7037 / n106 / sachen / **datalatch.cpp（mapper 218）** |
| `Page[]` / `PRGIsRAM` 直接访问 | 4 | 68 / coolgirl / mmc5 / n106 |
| EEPROM（24C0x） / 条码 | 2 / 1 | bandai / yoko；bandai ⚠️ **r5 实测更正：全仓 `24C0x` 只出现在 `src/boards/bandai.cpp`（26 处）⇒ EEPROM = 1 文件；`yoko.cpp` 无 EEPROM / 条码 / Flash 代码（只有 WRAM + 状态寄存器）** |
| Flash / CFI | 3 | cheapocabra / coolgirl / unrom512 |
| **真正使用 `g_cpu.timestamp_ref()`** | 3 | coolgirl / fns / mmc1（r1 的「周期/时间戳 10 文件」是**过命中 + 漏命中**，已废） |
| `FCEU_CheatAddRAM` | 45（49 处） | — |
| `SetupCartPRGMapping` / `SetupCartCHRMapping` | 55（71 处） | — |
| `FCEU_gmalloc` / `FCEU_malloc` | 54（68 处） | — |
| `AddExState` | 141 文件 / 278 处 | 单文件最多 `sachen.cpp` = 21 |
| `SetReadHandler` / `SetWriteHandler` | 256 / **307**（另有 3 行注释） | 口径：代码行 |
| dipswitch | **0** | addrlatch 已覆盖 |
| `public Cart` 子类 | **0** | legacy 板全是老式 `CartInfo` + handler 形态 ⚠️ **r5 实测已过时：78/141 个已注册 legacy 板文件已用新式 `MapperEntry{n, name, &Init, factory}` + Cart 工厂（`make_unique<XxxCart>`），仅 63 个仍是老式 ⇒ 本行与备注均不可再照抄**，见 P0 交付物 §七.4 |
| `MasterRomInfo`（game-DB） | **0（legacy 侧）** | 只出现在**已迁侧** `mapper_mmc3_rust.cpp:657-662` |

**LOC 最大的 legacy 板**：`coolgirl` 2357 · `mmc5` 1151 · `bandai` 634 · `mmc1` 602 · `n106` 548 · `vrc6` 546 · `90` 521 · `sachen` 472 · `69` 343 · `116` 343 · `onebus` 328 · `cheapocabra` 282 · `fns` 266 · `vrc2and4` 265 · `164` 252。

### 1.3 CPU 级 IRQ 钩子：调用点与函数体纯净度

- 调用点：`src/x6502.cpp:1075-1080` —— 每条指令后 `temp=_tcount; _tcount=0; if (hook) hook(temp);` ⇒ **每指令一次**，参数是刚执行指令的周期数。
- 37 个钩子（35 文件）函数体分类：
  - **34 个是纯计数 + `X6502_IRQBegin`**（无 `CartBR` / `CartBW` / `Page[]` / `setprg` / `setchr` / `setmirror` / `PPU[]` / `Wave[]`）——例：`18.cpp:96-105`、`vrc6.cpp:75-87`、`n106.cpp:102-111`；
  - **3 个例外**：`90.cpp:CPUWrap`（→ `ClockCounter()`，仍是纯计数）、`bandai.cpp:BarcodeIRQHook`（委托 + 条码）、`vrc6.cpp` 的 `set_map_irq_hook(nullptr)`（清钩子，非钩子体）。
- **结论**：语义可完全迁 Rust；但**每指令 FFI 是唯一能保持 parity 的形态**（把周期数批量投递到扫描线 / 写 handler 会移动 IRQ 断言时刻，parity-first 不可接受）。
- ⚠️ **未展开 helper**：以上只看了钩子**函数体**，P0 必须展开其调用链（如 `90` 的 `ClockCounter`、bandai 的条码分支）复核是否触碰总线 / PPU。
  - ✅ **r5（2026-12-26）已闭合：35/35 纯净** —— 钩子体 ∪ 同文件传递闭包逐条展开，**0 个触碰总线 / PPU**；计划点名的三个例外（`90:CPUWrap→ClockCounter→CCL` / `bandai:BarcodeIRQHook` / `vrc6:set_map_irq_hook(nullptr)`）经人工复核同样纯净。⇒ **C1「每指令 tick」语义可完全迁 Rust**，剩余阻塞项只有 P2 的性能实测。证据见 P0 交付物 §三.5。

### 1.4 框架容量现状

- `Plan` 定长 `MAX_PLAN_OPS = 32`；`PlanOp { kind: u8, aux: u8, _pad: u16, a: u32, b: u32 }`（`plan.rs:18,254-261`）。
- op kind **1–21 已实装**；**op 9 / op 10 在 `mapper_rust_exec.cpp:269-275` 被直接报错拒绝**；**op 22 / 23 不存在**（执行器 `static_assert` 链止于 21）。
- handler id **0..101**（`plan.rs:249`），`aux: u8` ⇒ **硬上限 255**。
- `MAX_CELLS = 24`；进程级 cell 2 个（`MMC3OPTS` / `ISREVB`）；固定槽 `latche` / `dipswitch`。
- ABI **rev 6**（r6 定档，见 `docs/plans/FCEUX11-mapper全量Rust迁移-P1-0-ABI定档-2026-12-26.md`）；C ABI 导出符号 **21** 个（probe / create / begin / power / write / read / resync / reset / event / process_cell / mmc3_reset_flag / mmc3_set_prg_mask / snapshot / close ＋ **rev 6 新增 7 个**：tick / audio_fill / audio_neo_fill / audio_hi_fill / audio_hi_sync / audio_region_changed / audio_kill）。
  - ⚠️ **rev 6 是加性的**：`aux` 仍 `u8`、handler id 仍止于 101、`MAX_CELLS` 仍 24、`MAX_PLAN_OPS` 仍 32（按 P0 容量需求表）⇒ **四族布局零变化**。新增的 7 个入口在接线前返回 `FCEUX11_MAPPER_ABI_REV6_NOT_WIRED`（-1），**绝不静默成功**。
  - **r8（P1-1）**：7 个入口中 **`tick` 已接线**（真实实现：trait 决定、C++ 执行 `X6502_IRQBegin`）；**6 个音频入口仍返 -1**（P1-2 接线）。
  - **r9（P1-2）**：**6 个音频入口已接线**（trait 6 方法默认空 → ffi 校验 → 共享桥 `RustExpansionAudio` adapter）；`count` 语义定死为 `end = (SOUNDTS<<16)/soundtsinc`（legacy `fill(count)` 的 `end&0xF` 残余不是样本数）。**7 个 rev6 入口全部接线完毕**。
  - ⚠️ **生成头的 mapper `#define` 块是手写的**（`src/rust/build.rs`）⇒ 只改 Rust 常量**不会**改生成头；两边由 mapper crate 的 `the_mapper_constants_reach_the_generated_header` 钉住。
  - ⚠️ **生成头不被 ninja 跟踪** ⇒ C++ 侧 `static_assert` 只在 TU 重编时求值 ⇒ rev 6 的原型另有 **Rust 侧文本锁**（`the_rev6_prototypes_reach_the_generated_header`）。
- 事件**只有 2 种**（`EVENT_HBLANK` / `EVENT_PPU_CHR_READ`），hook 变体 3 种。
- **既有 PPU 事件载荷被截断**：`mapper_mmc3_rust.cpp:558-560` 转发 `A & 0x1FFF` ⇒ **nametable 域（0x2000–0x3FFF）不可见**；而 `PPU_hook` 调用点包含 NT 取指（`pputile_template.cpp:136,239` · `ppu.cpp:1290,1428,1482` · `ppu_rendering.cpp:1001-1030,1248-1252`）。
- 唯一执行器 `apply_plan`；共享桥 `mapper_rust_bridge.{h,cpp}`（`HookHolder` 只有 hb / ppu 两槽，`mapper_rust_bridge.cpp:282-296`）；分派 `MapperBoard` trait + `FAMILIES` 表。

### 1.5 门禁与锚资产现状

- mapper 相关 ctest 项 **21** 项（`tests/CMakeLists.txt`，逐项核对一致）：`mapper_load_test` · `mapper210_mirror_test` · `mapper_reset_test` · `mapper0_phase_test` · `mapper0_golden_test` · `mapper_latch_golden_test` · `mapper_init_failure_test` · `mapper_op_setchr8r_test` · `mapper_reset_phase_test` · `mapper_handler_table_test` · `mapper_dipswitch_state_test` · `mapper_op_setchrmapping_test` · `mapper_p1_framework_test` · `mapper_mmc3_p2_test` · `mapper_mmc3_p3_test` · `mapper_addrlatch_golden_test` · `mapper_addrlatch_fingerprint_test` · `mapper_extmmc3_fingerprint_test` · `mapper_core_test` · `golden_savestate_test` · `mapper_byte_diff_rust_smoke`。
- 冻结指纹：`golden_mapper0_fingerprint.json` · `golden_mapper_latch_fingerprint.json`（40 用例）· `golden_addrlatch_fingerprint.txt`（18 板）· `golden_extmmc3_fingerprint.txt`（32 板）· `golden_mapper/*.bin` **154** 个 · `golden_savestate_hashes.json`；**音频锚已存在**：`tests/fixtures/golden_wav/` 与 `golden_wav_hq/`。
- Rust 侧 `#[test]` **197** 个 / 14 文件。
- **v2.1.5 收口基线**（来自外部 MMC3 计划 r13 记录，**P0 必须重跑复核**）：构建 EXIT=0 · license **680/58** · `ctest -LE perf` **71/71** · 外部板指纹 **411/0** · mapper crate **197/0** · f11qa **184/0** · G7 **0**。
- ✅ **r5 已重跑复核（2026-12-26，本机实测）**：构建 EXIT=0（Release / Ninja / VS 18 Community）· `ctest -LE perf` **71/71**（90.23 s）· license **680/58** EXIT=0 · `cargo test -p fceux11-mapper --lib` **197/0** · `cargo test -p f11qa` **184/0**（lib）+ **15/0**（集成）· 外部板指纹 **411/0**（未重跑，随外部计划 r13 记录）· G7 **0**（未重跑）。
  - ⚠️ 本机 `python` 是 Microsoft Store 存根（退出码 9009）⇒ 许可证门禁与 P0 脚本须用 `C:\Users\ikrx2\AppData\Local\Programs\Python\Python314\python.exe`。
  - **锚资产实测**：byte-diff case **176 条 / 159 唯一名**（其中 5 个无 golden：`mapper27` / `mapper30` / `mapper31` / `mapper35` / `mapper178`）· `golden_mapper/*.bin` **154** · `golden_savestate_hashes.json` **12 板** · `golden_wav` / `golden_wav_hq` 各 **4 板**（apusq / mmc1 / nrom / vrc6）· **`.unf` 夹具 0 个**。
  - **P0 交付物**：`docs/plans/FCEUX11-mapper全量Rust迁移-P0-清点与基线冻结-2026-12-26.md` + `docs/plans/FCEUX11-mapper全量Rust迁移-P0-逐板矩阵.md`（清点脚本 `scripts/mapper_audit/mapper_legacy_audit.py`）。

### 1.6 复核记录与对照表（r3 收敛）

**方法**：① **严格定义匹配**（只认「形参表后紧跟 `{`」的**定义**，排除 `registry.cpp` 里的**声明**）；② **函数体法** vs **定义文件法** 两套独立分类交叉；③ 独立复核 agent 逐条核对（只读，未构建）。

| 项 | r1 | r2 | 独立复核 | **r3 终值** | 判定 |
|---|---|---|---|---|---|
| iNES Rust / legacy | 94 / 141 | 93 / 142 | 94 / 141 | **94 / 141** | r2 错因：`registry.cpp:40` 的**声明**遮蔽了 `mapper_mmc3_rust.cpp:898` 的定义 ⇒ mapper **406** 被误判 legacy；严格匹配后恢复 |
| UNIF Rust / legacy | 58 / 100 | 63 / 95 | 63 / 95 | **63 / 95** | r1 正则过窄 |
| legacy 口径 | 143 文件 / 214 Init / 22,497 行 | 142 / 214 / 22,722 | 141+2 文件 / 210 raw / 22,773~23,002 | **已注册 141 文件 / 200 已注册 Init（另有 13 未注册）/ 22,562 行** | 统一为「已注册」口径；未注册 13 个单列 |
| CPU 级 IRQ 钩子 | **0（错）** | 35 | 35（+`_cart_helpers.cpp`） | **35** | r1 漏 `set_map_irq_hook` |
| `GameHBIRQHook` 安装 | 19 | 12（仅 hblank） | 14 | **14（11 个无 CPU 钩子）** | 排除注释行（`mmc5.cpp:970`）与非板文件 |
| 「周期 / 时间戳」 | 10 文件 | 已废 | 3 文件真用 `timestamp_ref()` | **3** | r1 既过命中又漏命中 |
| mmc3 board code | 74（sentinel 306–335） | 74（306–335） | 72（306–316） | **74（sentinel 306–316，11 个）** | 复核 agent 的 72 少算；以 `ALL_BOARD_CODES` 实数为准 |
| C ABI 符号 | 13 | 13 | 14 | **14** | 文档自己列了 14 个名字却写 13 |
| `PlanOp` 字段 | 未列 `_pad` | 未列 | 有 `_pad: u16` | **含 `_pad: u16`** | — |
| `MasterRomInfo` | bandai | bandai | 已迁侧 `mapper_mmc3_rust.cpp:657-662` | **legacy 侧 0** | bandai 只有条码 |
| `SetWriteHandler` | 309 | 309 | 307 代码 + 2 注释 | **307** | 口径统一为代码行 |
| `golden_mapper/*.bin` | 约 160 | 约 160 | 154 | **154** | — |
| 档 A 候选 | 86（无 IRQ） | 84 | — | **83** | 口径改为「已注册 + 无 IRQ 钩子 + 无硬特征」 |
| 「重状态仅 15/164」 | 有 | 已删 | 不成立（ffe/176/onebus/famicombox 同级） | **删除该断言** | — |

**可信度判定**：
- **可作为立项依据**：§1.1 / §1.2 / §1.3 / §1.4 的**结构性事实**（能力使用面、调用频次、框架容量与拒绝点、注册面分布）——均经**两套独立方法 + 独立复核 agent** 交叉确认，且分歧点已逐个定位到代码坐标。
- **仍需 P0 逐板核定**：① 耦合面是**文件级粗筛**（一个文件可能含多板，特征可能过命中）；② CPU 钩子纯净度**未展开 helper 调用链**；③ `AddExState` / handler / chip / malloc 计数未按板拆分；④ 档位归属是特征粗筛，**逐板矩阵才是结论**；⑤ 13 个未注册 legacy Init 的处置口径。
- **本轮未验证**：v2.1.5 的构建 / 门禁读数（按纪律未构建、未运行）。

---

## 二、可行性判定

### 2.1 三档定义（r3）

| 档 | 定义 | 判据 | 规模 |
|---|---|---|---|
| **A · 框架内可迁** | 只用现有已实装 op + 现有 2 种事件 + cells 即可表达 | 无 CPU / hblank IRQ 钩子，且无任何「硬特征」 | **83** 文件 |
| **B · 需框架扩容（不动不变式）** | 加性扩容：op 9/10 实装、op 22/23 新增、`CheatRam` 扩 cell、handler id / cells / plan 容量、UNIF 板名表与 profile 下沉 | 扩容后仍满足六条不变式 | 与 A / C 交叉 |
| **C · 需架构裁决** | C1 CPU tick · C2 音频 · C3 PPU 全地址 + hook2 · C4 运行期 chip / 外设 | 需要新事件面、持续回调或引擎 API 交互 | C1 **35** · C2 **5** · C3 **6+1** · C4 约 **12**（NT 6 / page 4 / flash 3 / dev 2） |

**交叉事实**：C1 ∪ 硬特征 = **47** 文件；**95** 个文件完全没有 IRQ 钩子；**11** 个文件仅用 hblank。

### 2.2 架构缺口表（r3）

| # | 缺口 | 证据 | 影响面 | 扩展所需改动 | 档 |
|---|---|---|---|---|---|
| G1 | **CPU 级 IRQ 钩子无入口**（每指令一次） | `x6502.cpp:1075-1080`；35 文件 `set_map_irq_hook` | 35 文件 | 新增**轻量 tick 入口**（不产 Plan / 不分配 / 不回调）+ **不变式限定修订**（Q9）+ 性能实测 | C1 |
| G2 | **扩展音频无 Rust 入口**（C++ 侧抽象已就绪） | `expansion_audio.h`（`ExpansionAudio` / `EXPSOUND`）· `sound.cpp:1444,1518,1525` 每帧 LQ/HQ | 69 / mmc5 / n106 / vrc6 / vrc7 | 新增采样入口（`fill(count, out_ptr)` / `hi_fill` / `hi_sync` / `region_changed` / `kill`）+ C++ 薄 adapter；**VRC7 例外**（`emu2413.c` + `FCEUSTATE_INDIRECT "VRC7"`） | C2 |
| G3 | **PPU 事件地址被截断**（`A & 0x1FFF`） | `mapper_mmc3_rust.cpp:558-560` | 80 / 90 / 96 / dance2000 / mmc2and4（NT 域）；coolgirl（CHR 域，可复用） | **新增全地址事件 kind**（不改既有 kind，既有 MMC3 板零影响） | C3 |
| G4 | `GameHBIRQHook2` 未接（HookHolder 只有 hb / ppu 两槽） | `mapper_rust_bridge.cpp:282-296` · `ppu_rendering.cpp:797` | 90 | 第二 hook 槽 + 每扫描线事件 kind | C3 |
| G5 | op 9 `SetMirrorW` **声明未实现** | `mapper_rust_exec.cpp:269-271` | ks7037 / sachen | `PlanOp` 需 4 参数或新变体 + 执行器 case + 编号锁（**须显式推翻历史「保持拒绝」裁决**） | B |
| G6 | op 10 `SetNtaMem` **声明未实现** | `mapper_rust_exec.cpp:273-275` | 90 / cheapocabra / n106 | 需「cell 索引 / 指针 + ram 标志」效果语义 | B |
| G7 | **运行期 chip / 缓冲区分配无 op**（op 22/23 不存在） | 执行器 `static_assert` 止于 21；chip 映射 55 文件 / `FCEU_gmalloc` 54 文件 | MMC5 大 PRG-RAM、164、cheapocabra、bandai、coolgirl Flash | 新增 op 22/23 或 `MapperInit` 增 chip 槽；`MAX_CELLS = 24` 复核 | B / C4 |
| G8 | `CheatRam` 只作用于 WRAM | `plan.rs` op 13 | 45 文件 | 扩到任意 cell / 地址 | B |
| G9 | handler id 容量 **101 / 255** | `plan.rs:249`（`aux: u8`） | 剩余 ~563 次 handler 安装（256 + 307） | P0 需求表；不足则 ABI 变更（Q3） | B |
| G10 | cells 容量 24（`sachen` 单文件 21 个 `AddExState`） | `state_cells.rs:35` | 重状态板 | P0 需求表 + 上限锁 | B |
| G11 | plan 容量 32（已迁最坏实测 30） | `plan.rs:18` | coolgirl / mmc5 power 期 | 实测 + 上限锁 | B |
| G12 | UNIF 板名表仍在 C++（158 行） | `src/unif_bmap.h` | UNIF-only 板 | Rust 侧板名 ↔ board code 表 + ABI 查询（或维持 sentinel） | B |
| G13 | 板级数据表硬编码 C++（`kProfiles[]`、hook 判定、Flash 常量） | `mapper_mmc3_rust.cpp:90-180,735-740` | 全部（维护性） | profile 字段下沉或形式化 | B |
| G14 | init 失败只有单一全局 bool | `mapper_rust_exec.h` | 全部 | 可选：扩错误码 / 按板归属 | B（可选） |
| G15 | 外设交互：条码（bandai）、game-DB（已迁侧 `MasterRomInfo`） | `bandai.cpp` · `mapper_mmc3_rust.cpp:657-662` | bandai | **条码留 C++ 薄壳**（引擎 API，无映射决策）；EEPROM / Flash 状态机可迁 Rust | C4 |
| G16 | 调试器 / trace 无接口 | `mapper_rust_bridge.h` | 调试功能 | 另立项 | 登记 |
| G17 | **13 个未注册 legacy Init**（NSF 变体 / GenMMC1 / GenMMC5 / Mapper176 / MapperNNN / SFROM / SHROM / SL2ROM / VRC24） | 见 §1.1 | 口径 | P0 核定是否纳入「全量」范围 | 口径 |

### 2.3 四个分水岭（P2 必须试点验证）

1. **C1 CPU tick**：唯一 parity-safe 形态是每指令进入 Rust。**必须实测**（~1.8M 次/秒 × 轻量入口；预算 ≤ +2%）。**不得**用「批量投递」替代（会移动 IRQ 断言时刻）。
2. **C2 音频**：每帧 LQ + HQ 各一次调用 ⇒ 开销可忽略；风险在 **parity**（`golden_wav` / `golden_wav_hq` 可作锚）与 **VRC7 OPLL**。
3. **C3 PPU 全地址 + hook2**：新事件 kind（不改既有）+ 第二 hook 槽；须验证每扫描线 / 每次取指的开销。
4. **C4 运行期 chip / 外设**：op 22/23 + NT 映射 + EEPROM / Flash 状态机；须验证「Rust 决定、C++ 执行」在运行期仍成立（**不得**把掩码数学搬进 Rust）。

### 2.4 与不变式的关系

沿用六条不变式（Rust 决定 / C++ 执行 · 单一拓扑 · 未知即硬错 · parity-first · 事件通道单向 · 已迁路径 C++ 残留只准是引擎接线）。

- **档 B 全部满足**。
- **C2 / C3 / C4 满足**（新增入口均为**单向 C++ → Rust**，Rust 只写 caller 提供的 buffer / 只产 Plan 与 IRQ 掩码）。
- **C1 需要对第 1 条作限定修订**（Q9）：允许在**指令边界**进入一个**只做纯计数与 IRQ 掩码**的轻量 tick 入口，**禁止**分配 / 回调 / 总线访问 / 产 Plan。若业主不接受 ⇒ 35 个 CPU 钩子板只能走「C++ 薄壳 + 登记」或「不迁」。

### 2.5 容量与性能预算

- handler id 101/255 · cells 24 · plan 32 ⇒ **P0 必须出三张需求表**。
- 性能：已迁 MMC3 每扫描线 FFI 实测 **+0.23% / +0.57%**（预算 ≤ +2%，advisory）；**C1 tick 与 C3 每次取指事件尚无本机数据 ⇒ P2 阻塞项**。

---

## 三、裁决项 · **业主裁决（r4 已采纳）**

| # | 事项 | **裁决** | 依据与取舍 |
|---|---|---|---|
| **Q1** | 「全量」定义 | **b) 默认目标 = 注册表全覆盖（iNES 235 + UNIF 158）+ 13 个未注册 legacy Init 单列口径**，允许「显式登记的不可迁类」，登记须同时满足：① P2 试点证据（不可表达或超预算）；② 业主逐条确认；③ 写入 CHANGELOG Known limitations 与本计划 §八 | a) 纯全覆盖会逼出「为迁而破不变式」；c) 只做 A+B 会留下 47 个文件的 legacy 岛、共享内核删不掉 ⇒ 收益归零。**另：`116.cpp`（C++ 自实现）与 `mapper 218`（datalatch 里的 legacy 岛）都计入范围** |
| **Q2** | 四类 C 能力的落法 | **逐类定**：**C1** = 新增轻量 tick 入口 + 不变式限定修订（Q9）+ 性能硬前置；**C2** = 新增采样入口对接 `ExpansionAudio`（Rust 拥有芯片状态与合成），**VRC7 例外**走「状态迁 Rust、OPLL 合成留 C++」；**C3** = 新增全地址 PPU 事件 + 第二 hook 槽；**C4** = op 22/23 + NT 映射 + EEPROM / Flash 状态机迁 Rust，**条码留 C++ 薄壳** | 依据：34/37 CPU 钩子是纯计数 + IRQ（语义可迁）；音频每帧一次调用（开销可忽略，且已有 C++ 抽象与 `golden_wav` 锚）；NT 域必须新事件（既有事件截断地址）；条码是引擎 API 而非映射决策 |
| **Q3** | ABI rev 5 → 6 | **a) 允许，且一次性定档**：新增 tick / 音频 / 全地址 PPU / hook2 符号；`aux` 是否扩宽**由 P0 需求表决定**（≤255 则**不扩**，避免无谓 ABI 变更）；cells / plan 容量按需求表一次上调；rev 6 **单独提交、单独评审**，既有四族指纹逐字不变 | 多次 ABI 变更会重复「既有族零回归」验证成本；不必要扩宽会增加布局锁维护面 |
| **Q4** | 锚策略 | **a) 硬前置**（冻结指纹 + 手抄 op 级期望表），允许在 P0 / P1 **批量补锚**；无锚板不得迁 | 既有教训：自捕获指纹曾无法检出问题（`dup_program` 使 PRG 不可观测）、单腿变异测不出 |
| **Q5** | 分批与发版 | **a) 按族分批、每批独立门禁与提交、版本不动**；全量收口后由业主决定是否发 **minor 2.2.0** | 过渡态含新通道（tick / 音频 / PPU），中途发版会把过渡态暴露给用户；架构级变更不宜 patch |
| **Q6** | 性能门禁 | **a) advisory + 分能力预算**，其中 **C1 tick 为阻塞项**（超 ≤ +2% 即退回 / 登记） | 沿用 runner 性能差异导致 CI 事故的既往史；但 tick 是每指令热路径，必须实测阻塞 |
| **Q7** | legacy 删除时机 | **a) 迁完一族删一族**（编译器逼删），删除提交单独可回滚 + 守卫名单同步 | addrlatch 实测：迁完即出现未引用函数报错，提前删除更安全 |
| **Q8** | crate 依赖策略（新增） | **保持零依赖叶子 crate**：VRC7 OPLL **不引入外部 crate**；要么另立项手写 Rust OPLL，要么留 C++ | 既有不变式（零依赖）+ 许可证 / 审计面 |
| **Q9** | 不变式限定修订（新增，C1 的前提） | **接受**：把「Rust 不进取指与读热路径」修订为「不进入**取指 / 读**热路径；允许在**指令边界**进入一个**只做纯计数与 IRQ 掩码**的轻量 tick 入口，该入口**禁止**分配 / 回调 / 总线访问 / 产 Plan」 | 不接受 ⇒ 35 个 CPU 钩子板无法迁（只能薄壳 / 登记）；接受 ⇒ 必须配性能硬前置与「tick 入口纯净性」守卫 |

> **说明**：Q1–Q9 已由业主于 2026-12-26 采纳为裁决（r4），本节自此**作为实施依据**；后续若推翻某条，须按既有规矩就地标注「rN 已推翻，别照着做」。

---

## 四、阶段编排（r3）

> 出口判据写法：先写「**允许的改动范围**」，再写「**必须为空的检查**」，不写「零改动」这种绝对句。

### P0 · 清点、锚盘点与基线冻结（不写业务）
- 交付：① **逐板矩阵**（200 个已注册 legacy Init × 维度：写窗口 / wrap / handler / 状态标签 / chip / 内存 / **IRQ 形态（无 / hblank / CPU tick）** / **CPU 钩子调用链可观测性（是否触碰总线或 PPU）** / **PPU 地址域（CHR / NT）** / 音频芯片 / 外设 / 档位）；② 档位定案（替换本文件粗筛）；③ op / handler id / cells / plan **容量需求表**；④ 锚盘点（每板金标 / 冻结指纹 / 手抄 op 表 / 音频 `golden_wav` 覆盖，缺口清单）；⑤ 计数同步清单（`mapper_load_test` A1/A2、`unif_load_test`、`mapper_handler_table_test` 硬编码名单、tests.json）；⑥ **基线冻结读数**（重跑 §1.5 全部门禁）；⑦ 核定 `mapper 218`、`116.cpp` 与 **13 个未注册 legacy Init** 的归属。
- 允许改动：文档与探针脚本。必须为空：源码 / 注册表 / 版本号 / web。

### P1 · 框架扩容（不迁板）
- 内容（按 Q2 / Q3 裁决）：**tick 入口** · **音频采样入口 + `ExpansionAudio` adapter** · **全地址 PPU 事件** · **第二 hook 槽 + 扫描线事件** · op 9 / 10 实装（显式推翻历史裁决）· op 22 / 23 新增 · `CheatRam` 扩 cell · handler / cells / plan 容量 · UNIF 板名表与 profile 下沉。
- 出口：既有四族（nrom / datalatch / addrlatch / mmc3）指纹与门禁读数**逐字不变**；跨家族契约变更**单独提交、单独评审**；每条新断言配变异体；**tick 入口纯净性守卫**（禁止分配 / 回调 / 总线访问 / Plan）。

### P2 · 分水岭试点（3 板，覆盖四类）
- 建议代表板：**`90`**（C1 tick + C3 hook2 + NT 域 PPU + `setntamem`）· **`vrc6`**（C2 音频 + C1 tick）· **`mmc5`**（C4 运行期 chip / 大状态 + 音频 + hblank）。
- 出口：四类能力各自的**可表达性结论 + 性能实测（tick 为阻塞项）+ parity（含 `golden_wav` / `golden_wav_hq`）+ 变异体闭合**；任一类不可行 ⇒ 显式登记「不迁」并写清理由。

### P3..Pn · 按族分批
- 每批：锚（冻结指纹 + 手抄 op 表）→ 迁 → 指纹 / 金标零漂移 → 变异体全闭合 → **单独提交**；每批后收缩「legacy 调用方显式名单」守卫。
- 顺序建议：**83 个档 A** → **11 个仅 hblank** → **35 个 CPU tick 板（按族）** → **20 个硬特征板**。
- ⚠️ **r7 细化（并行执行细则）**：族划分与并行协议见 `docs/plans/FCEUX11-mapper全量Rust迁移-P3-族划分与并行执行协议-2026-12-27.md`（141 文件 → **66 族**，最大 8 板/族）。**P1 五步必须串行**；**P3 可并行 4–8**（族为单位）。⚠️ **op kind / handler id / 板码是全局稀缺资源，必须集中分配**；每个 agent 必须一个 `git worktree` + 独立 build dir + `CARGO_TARGET_DIR`。

### P-final · legacy 清零与收口
- 内容：删除 legacy 内核与头文件导出、守卫收口、计数同步、文档归档（`docs/history/plans/`）、CHANGELOG 与版本口径（按 Q5）。

---

## 五、门禁与验收总表（r3）

| 门禁 | 判据 |
|---|---|
| 构建 | EXIT=0（VS DevShell Release）+ `scripts/license_headers/check.py` EXIT=0 |
| `ctest -LE perf` | 基线不回归（P0 冻结读数）；新增锁项只增不减 |
| `cargo test -p fceux11-mapper` / `-p f11qa --lib` | 基线不回归（P0 冻结） |
| 冻结指纹 | 每批逐字节 / 指纹不变；无锚板**先补锚再迁** |
| 金标 | `golden_mapper/*.bin`（154 个）· `mapper_byte_diff` · `golden_savestate_hashes.json` 零漂移 |
| **音频锚** | `tests/fixtures/golden_wav/` · `golden_wav_hq/` 对音频板零漂移 |
| **tick 性能（阻塞）** | C1 板实测 ≤ +2%（超预算即退回 / 登记） |
| **PPU 全地址锁** | 新事件 kind 不得改变既有 `EVENT_PPU_CHR_READ` 语义与 MMC3 板读数 |
| `mapper_load_test` / `unif_load_test` / `mapper_handler_table_test` | 名单同步后全绿 |
| blargg / F11QA | 12 条冻结失败逐字不变；kgmqa 不新增 `pass_to_fail` |
| 变异测试 | 每条新断言 ≥ 1 个变异体；注入 → 红 → 对齐预期 → 还原 → 绿，全部闭合 |
| 残留自检 | 无 `MUTATION-` 残留、工作树洁净、生成头常量可见 |

---

## 六、反向守卫（与代码同提交）

沿用 G1–G12 并追加：

- **G13** tick 入口**纯净性**（禁止分配 / 回调 / 总线访问 / 产 Plan；只允许计数 + IRQ 掩码）；
- **G14** 音频采样入口**单向性**（Rust 只写 caller 提供的 buffer，不得回调 C++）；
- **G15** 新 PPU 事件**全地址**语义锁 + 既有事件语义不变锁；
- **G16** op 9 / 10 / 22 / 23 编号锁与「未实现即硬错」锁；
- **G17** handler id / cells / plan 容量上限锁；
- **G18** 「legacy 调用方显式名单」随批次收缩（**禁止**退回计数式）；
- **G19** UNIF 板名表与 sentinel 一致性；
- **G20** 注册面覆盖锁（iNES 235 / UNIF 158 的 Rust 覆盖计数随批次单调上升）。

---

## 七、风险与 kill criterion（r3）

| # | 风险 | 缓解 / kill criterion |
|---|---|---|
| R1 | C1 tick 性能超预算 | P2 实测；**kill**：超 ≤ +2% 即该类退回「C++ 薄壳 + 登记」或「不迁」 |
| R2 | C1 tick 破坏不变式 | Q9 修订 + G13 守卫；**kill**：若必须回调 / 读总线才能表达 ⇒ 不迁 |
| R3 | 音频 parity 漂移 | `golden_wav` / `golden_wav_hq` 锚 + 每板独立捕获；VRC7 走「OPLL 留 C++」 |
| R4 | NT 域 PPU 事件影响既有板 | 新增 kind、不改既有；既有 MMC3 板读数逐字不变 |
| R5 | handler id / cells / plan 容量不足 | P0 需求表；**kill**：不得靠「跳过 / 截断」绕过 |
| R6 | 无锚板（大量 legacy 板无金标） | 先补冻结指纹 + 手抄 op 表再迁 |
| R7 | 体量失控（22.5k 行 / 200 已注册 Init） | 按族分批 + 每批独立门禁与提交；单批超阈值即拆批 |
| R8 | 计数漂移（注册名单 / tests.json / A1 名单） | P0 计数同步清单，每处改动配变异体 |
| R9 | 构建陷阱（生成头 / PCH / ninja 不跟踪头） | 沿用既有三条 |
| R10 | 变异体还原漏做 | 脚本 `try/finally` + 提交前 `MUTATION-` 扫描 |
| R11 | **既有「整族清零」口径漏项**（mapper 218） | P0 核定并处置；同步复核其它「已清零」族是否还有 legacy 岛 |
| R12 | **清点脚本自身出错**（本轮已发生两次：漏 `set_map_irq_hook`、声明遮蔽定义） | P0 清点脚本必须**两法交叉 + 逐条断言**，并把「口径」写进文档；关键计数配变异体（改一条数据必须让统计红） |

---

## 八、登记项（本计划不做，但不许忘）

1. **`mapper 218` 是 `datalatch.cpp` 里的 legacy 岛**（`datalatch.cpp:222-245`，用 `SetupCartMirroring` + NT 映射）⇒ 与「datalatch 整族 26/26 清零」的历史口径冲突，P0 必须核定并处置。
2. **`116.cpp` 仍保留 C++ 自实现**（外部 MMC3 计划 D3-B）⇒ 全量口径需明确归属。
3. **13 个未注册 legacy Init**（NSF 变体 / GenMMC1 / GenMMC5 / Mapper176 / MapperNNN / SFROM / SHROM / SL2ROM / VRC24）⇒ 口径见 Q1。
4. op 9 / 10 的历史裁决是「保持拒绝 + 登记为未实现能力」⇒ 本计划若实装，**必须显式推翻该裁决**并单独评审。
5. VRC7 OPLL（`emu2413.c` + `FCEUSTATE_INDIRECT "VRC7"`）⇒ 按 Q2 裁决走「状态迁 Rust、合成留 C++」；手写 Rust OPLL 另立项（且须保持零依赖）。
6. 调试器 / trace 接口（G16）另立项。
7. 已知 legacy 怪癖（parity-first 只登记不改）继续沿用；发现「已证实会破坏运行的缺陷」另立专项。
8. 门禁基线数字（§1.5）来自 v2.1.5 收口记录，P0 必须重跑复核后再写进本计划。 ✅ **r5 已重跑复核**，读数见 §1.5 与 P0 交付物 §一（外部板指纹 411/0 与 G7 0 未重跑，沿用外部计划 r13 记录）。
9. **mmc5（mapper 5 + UNIF EKROM/ELROM/ETROM/EWROM）登记为「不可迁」**（Q1 显式不可迁类）：P2 证据 = P2-0 §五 GAP-M1（cells 38>24）/ M2（`mmc5_bg/spr_vpage` 无 op）/ M3（`FFCEUX_PPURead/Write` + `ppu_rendering` 硬调 `MMC5_hb` + `MMC5Hack*` 反向耦合）；r15 裁决 D2=A；CHANGELOG `[Unreleased] Known limitations` 已登记。
10. **P1-0 的「不再出现 rev 7」自 r15 起作废（仅加性）**：P2 为 C2 音频新增 **1 个只读时钟入口**（`fceux11_mapper_audio_set_clock`，rev 6 的 7 个签名 / 2 个 kind / 全部 `#[repr(C)]` 布局逐字不变）；rev 6→7 需同步三处旧版号断言。

---

## 九、变更记录

| 轮次 | 日期 | 内容 |
|---|---|---|
| r1 | 2026-12-26 | 立项 + 可行性分析（只读清点）。**未改代码、未构建、未跑门禁、未 push。** |
| r2 | 2026-12-26 | 自复核：修正 r1 三处错误（`set_map_irq_hook` 35 文件；UNIF 58→63；定位 `mapper 218` legacy 岛）；补 CPU 钩子调用点与纯净度、PPU 事件地址截断、音频抽象与调用频次、hook2 频次；重写缺口表与分档；给出 Q1–Q9 建议裁决。 |
| r4 | 2026-12-26 | **业主采纳 Q1–Q9 为裁决**：§三 由「建议裁决」转为「业主裁决」，P1 内容与 VRC7 处置改为按裁决表述；其余内容不变。**仍未改代码、未构建、未跑门禁、未 push。** |
| **r23** | **2027-01-01** | **P3-3B 第 3 批迁移收口**：12 个中风险族（`origH01`..`origH12`）/ 21 个 legacy 板文件 / 38 个板面全部迁 Rust；worker 提交 `4cb7f5f`(A) / `e118561`(B) / `1f76d51`(C) / `e268193`(D)，合并 `41176b3` / `0871dff` / `1a6be95` / `15751c0`，集成者另落 `7707db3`（ffi 未认领板 99→26 + 审计基线）与 `9a4bea0`（审计基线 rebase）；变异 **63/63**；终门禁（主树 Release）构建 EXIT=0 · `ctest -LE perf` **105/105** · mapper **706/0** · formats 171/0 · f11qa 185/0 · license 714/58 · UNIF 158/125/0 · 审计 self-test **6/6**。计数：iNES **184/51** · UNIF **125/33** · Init **253/88** · 注册 legacy Init **75** · legacy 文件 **44** · 行数 **12646** · 族 43→**31**（中风险清零）· 无锚 23→**17**。sentinel 新区间 **630..659**（本批 630..634）；handler id 改桥内 `constexpr`（不动 plan.rs / build.rs / mapper_rust_exec.cpp）实测可行。交付件：`docs/plans/FCEUX11-mapper全量Rust迁移-P3-第3批迁移收口-2027-01-01.md`。下一批 = 中高 6 族（先补 4 个无锚板）+ 高 25 族（C1 tick / C2 音频 / C4 外设门禁）。 |
| **r22** | **2026-12-30** | **P3-3A 锚先行收口**：12 个中风险族（`origH01`..`origH12`）/ 21 个 legacy 板文件的族级冻结指纹合入 `main`（worker 提交 `0b1edad` / `368d3fe` / `ef2f73f` / `f1fa707`）；**39 场景 / 1126 步 / 1166 断言 / 46/46 变异**；未迁板、未改产品源码、未分配 handler/op/板码。主树（**Release**，与 CI 口径统一）构建 EXIT=0 · ctest **101/101** · mapper **547/0** · formats 171/0 · f11qa 185/0 · license 706/58 · UNIF 158/100/0 · 审计 6/6。交付件：`docs/plans/FCEUX11-mapper全量Rust迁移-P3-第3批锚先行收口-2026-12-30.md`。下一阶段 = P3-3B 迁移（前置：为 5 个 UNIF 名申请新 sentinel 区间）。 |
| **r21** | **2026-12-29** | **P3 第 2 批迁移收口（16 族全部迁完）**：B `9b8532a` / A `b338a90` / D `1cd9eda` / C `36d5be5` 四组合并，集成者另落 op 27 `SetPrg2r`（`fa6e37d`）、mapper 244 行掩码补测（`8dfa8dd`，变异由不红变为精确红）与审计基线 rebase（`2dbf153`）；主树构建 EXIT=0 · ctest **97/97** · mapper **546/0** · formats 171/0 · f11qa 185/0（+5/6/4）· license 706/58 · UNIF 158/100/0 · 审计 self-test **6/6**；worker 变异 8+10+11+16 = **45/45**（另集成者 1 条）；iNES 面 151/84 · UNIF 名 100/58 · Init 215/126 · legacy 板文件 65 · legacy 行数 15506；handler 0..231、sentinel 300..335 与 600..629 全部用满。生成器刷新为 **43 族 / 低 0 / 无锚 23** ⇒ 低风险族清零。交付件：`docs/plans/FCEUX11-mapper全量Rust迁移-P3-第2批收口-2026-12-29.md`。 |
| **r20** | **2026-12-29** | **P3-2B pilot 完成**：origF40（mapper 222）与 origF41（mapper 471）迁 Rust（`2422f1e` / `964666b`，合并 `488b3b4`）；handler 225/226；既有 golden 原样通过；pilot 变异 11/11；主树构建 EXIT=0 · ctest **92/92** · mapper **340/0** · formats 171/0 · f11qa 185/0 · license 698/58 · UNIF 67/0 · 审计基线 rebase 后 self-test 6/6。生成器刷新为 59 族 / 低 16 / 无锚 63，剩余 16 族进入迁移。 |
| **r19** | **2026-12-29** | **P3-2A 锚先行收口**：4 个 detached worker（`a765c14` / `bd8b3a9` / `d9f0fee` / `98dca6c`）合入（`84997f4` / `9e28922` / `cc84432` / `7417dec`）；18 族 / 55 文件 / 42 真实无锚全部有 legacy 冻结锚，1758 golden 步、1806 断言、14/14 变异；4 个组级锚门禁入 ctest，主树 **91/91**；未迁板、未改产品源码/handler/op/sentinel。下一阶段 = P3-2B 迁移，先做 `origF40/F41` pilot。 |
| **r18** | **2026-12-29** | **P3 第 2 批前置完成（不迁板）**：① 审计 `anchor_inventory` 改为读取 A1 拆分后的 `runner/mapper_cases/*.rs`（旧口径 69 → 当前 65；变异验证：旧路径 69 / 修复 65）；② 加性 op **26 SetChr2r**（mapper 77 / 第 2 批需要；`plan.rs` / `build.rs` / 执行器 / `mapper_op_chr2r_test`，变异 2/2）；③ P3 协议 r4 + 族表 CSV 刷新到当前 **61 族 / 低 18 / 无锚 65**；④ 新建第 2 批执行基线：18 族 / 55 文件 / 42 真实无锚、4 worker 锚先行分组、handler 147..231 保守预留、30 个 sentinel 预留 600..629（不提前写 `unif.rs`）；⑤ 门禁：构建 EXIT=0 · ctest **87/87** · mapper **317/0** · formats 171/0 · f11qa 185/0 · license 694/58 · UNIF 158/67/0 · 审计 self-test 6/6。**未迁板、未改版本号、未建分支。** |
| **r17** | **2026-12-29** | **P3 第 1 批完成（低风险有锚族：F01 / F05 / F15 / F47 / F48）**：5 族 / 21 个 legacy 板文件 / 23 个 iNES 面 / +3 UNIF 板名（CC-21->27、Supervision16in1->53、SL12->116）迁 Rust 后端；前置加性 op **24 SetPrg16r** / **25 SetPrg32r**（`67e1294`，`mapper_op_prg16r32r_test`）；handler id **113..=146**；`dispatch.rs` 11 族（`nrom,datalatch,addrlatch,mmc3,m90,vrc6,f01,f05,f15,f47,f48`）；每族先 legacy 捕获族级指纹 `golden_f{01,05,15,47,48}_fingerprint.txt`（202/234/184/33/74 步；多板子进程隔离）后迁移、不重捕获；5 个合并提交（`bf956cb`/`5af71ed`/`a904ea4`/`5aacd5b`/`24e76cb`，无新建分支）；主树：构建 EXIT=0 · ctest **86/86** · mapper **316/0** · formats **171/0** · f11qa **185/0** · license **694/58** · UNIF 158/67/0 · 审计基线 rebase（self-test **6/6**，`--expect-baseline` 交叉核对仍报既有 `Vrc6RustInit`，P2 遗留）· 变异体 **73/73**；未改版本号。交付件：`docs/plans/FCEUX11-mapper全量Rust迁移-P3-第一批收口-2026-12-29.md`。 |
| **r16** | **2026-12-27** | **P2 分水岭试点完成（90 / vrc6 / mmc5）**：按 r15 裁决由 2 个并行 worker（worktree `wt-m90` / `wt-vrc6`）完成并合并（`c801c19`）。① **P2-1 mapper 90**（`6df2936` 锚 + `1331538`）：先 legacy 捕获 `golden_mapper90_fingerprint.txt`（124 步，覆盖 8 写窗口/tekprom·tekvrom·mira/IRQ 三路径/togglie/M90Restore/18 chunk/页读回），再迁 Rust `boards/m90` + `mapper_90_rust.{h,cpp}`（handler id **102..111**，TEK90 随 `Mapper90_Init` 走 Rust + `mapper90_unif_test`）；tick 微基测初版 34.18 超 ≈33 预算→等价优化后 **8.0–8.6 ns/call**（≈0.51% 帧）；变异体 9/9；② **P2-2 vrc6（mapper 24）+ ABI rev 7**（`04af72e`）：加性新增 `fceux11_mapper_audio_set_clock(ctx,soundtsinc,nesincsize)`（`ABI_REVISION` 6→7，rev6 七签名/布局不动，三处旧版号断言同步）；adapter 修正（时钟在每次 fill/hi_fill 前同步；**HQ `hi_fill` 改传 `SOUNDTS`**；写后 `audio_flush_after_write`）；Rust `boards/vrc6`（11 cells / 28B 快照 / LQ·HQ 合成 / handler **112** / G13 tick）；`Mapper26` 留 legacy；LQ/HQ `vrc6a` 金标逐字节过；变异体 8/8；③ 共享文件冲突 5 处手工合并；`dispatch.rs` 六族；审计脚本 `PLAN_BASELINE` rebase（self-test 6/6）；formats UNIF 表 64/94；④ 验证（主树全源重编）：构建 EXIT=0 · `ctest -LE perf` **80/80** · mapper **239/0** · formats **171/0** · f11qa **185+15/0** · license **684/58** · 176 案/金标零漂移；P2 新增变异体 **17/17**；⑤ mmc5 按 Q1 登记不迁（P2-0 §五 + §八 9 + CHANGELOG Known limitations）。**未改版本号。** 交付件：`docs/plans/FCEUX11-mapper全量Rust迁移-P2-试点收口-2026-12-27.md`。 |
| **r15** | **2026-12-27** | **D1/D2/D3 最优解裁决（业主授权「请你分析出一个最优解」；不改产品源码）**：**D1 = A**（vrc6 音频：加性 ABI **rev 7** 新增 1 个只读时钟入口，桥在每次 `fill/hi_fill` 前同步 `soundtsinc/nesincsize`（`sound.cpp:1749-1762` 顺序陷阱已记）；修 adapter 的 **HQ 域**——`hi_fill` 传 `SOUNDTS` 而非 `end`；写后 flush 用桥层 fill/hi_fill 复刻 legacy `run_sfun`；显式推翻 P1-0「不再 rev 7」仅限此加性一项）· **D2 = A**（mmc5 + EKROM/ELROM/ETROM/EWROM 按 Q1 显式登记「不可迁」，证据 = P2-0 §五 GAP-M1/M2/M3；已写 §八 第 9 项 + CHANGELOG Known limitations）· **D3 = A**（立即只迁 mapper 90；209/211 留 legacy；TEK90 同 `Mapper90_Init` 路径随 90 并补 UNIF 冒烟）。另：「不再出现 rev 7」列为本计划 §八 第 10 项作废记录。交付：P2-0 文档 §八 r2。 |
| **r14** | **2026-12-27** | **P2-0 完成（S1 + S2 预勘察，只改本机构建配置 + 文档，不改产品源码）**：① **S1** 本机 `build/` 的 ninja 依赖全为 `#deps 0`（根因：CMake 4.3.1 中文 locale 把 `cl /showIncludes` 输出的 UTF-8 前缀按 ANSI 解码，`CMake{C,CXX}Compiler.cmake` / `rules.ninja` 写成乱码 ⇒ 永不匹配）⇒ 改回 `注意: 包含文件:  ` + 重配后实测 `#deps 58` 且含 `mapper_rust_exec.h`；给出新 build dir 配方（配置后验 `ninja -t deps`，为 0 则修前缀重配）；② **S2** 三板逐项映射到现有面：**mapper 90 完全可表达**（op 1/3/4/5/6/7/8/10/11/12/17/21 + tick(CPUWrap) + hook2(EVENT_SCANLINE2) + PPU 全地址(EVENT_PPU_FULL) + reset(togglie) + 18 cells ≤24；需 spec 传 CHR 尺寸算 `CHRmask1`）· **vrc6 映射/IRQ/cells(12) 可表达，但音频有两个 rev-6 缺口**（GAP-V1 `nesincsize`/`soundtsinc` 未暴露且 `region_changed` 无参；GAP-V2 写寄存器即按当前 SOUNDTS 刷新，write 入口无时间参数）· **mmc5 当前不可表达**（GAP-M1 savestate chunk 展开 **38 > MAX_CELLS 24**（P0 按 AddExState 调用点计低估）· GAP-M2 `mmc5_bg/spr_vpage` 指针表无 op · GAP-M3 `FFCEUX_PPURead/Write` + `ppu_rendering` 硬调 `MMC5_hb` + `MMC5Hack*` 全局的反向耦合）；③ 提 **D1**（vrc6 音频：A 加性 rev 7 / B 薄壳合成留 C++ / C 不迁）、**D2**（mmc5：A 登记不迁 / B 引擎面扩张专项）、**D3**（90 开工切分）待业主裁决。**未改产品源码、未迁板。** 交付件：`docs/plans/FCEUX11-mapper全量Rust迁移-P2-0-试点可表达性预勘察-2026-12-27.md`。 |
| **r13** | **2026-12-27** | **CI #249 红 → 修 P1-4 连带旧断言（不改产品源码）**：F11QA #249 唯一红项 `mapper_p1_framework_test` 的 P1-a 旧断言「kind 9/10 仍被拒绝（D2）」在 P1-4 推翻裁决后失效 ⇒ 删两条旧拒绝腿（正向覆盖在 `mapper_op_p1_4_test`）、保留 unknown-kind 硬错腿。⚠️ 本机漏检根因：本地 `build/` 的 ninja `#deps 0`（头文件依赖未入库）⇒ 目标级构建不重编其他测试 obj（旧断言二进制假绿；3 个旧 `Env` 布局测试 obj 重链后段错误）⇒ 处置：刷新全部源 mtime 做等价干净重编后 `ctest` **77/77** 全绿。**CI 干净构建不受此坑影响；未改产品源码、未改 ABI。**
| **r12** | **2026-12-27** | **P1-5 完成：UNIF 板名表下沉 + MMC3 profile 形式化（P1 收口）**：① **P1-5a** formats `UnifBoardInfo` 加 `board_code: i32`（158 条逐条填：63 Rust = iNES 号或 UNIF-only 哨兵 300..=335；95 legacy = −1），表由 `scripts/mapper_audit/gen_unif_board_codes.py` 从源码推导（`--check` 漂移门禁：158 名 / 63 Rust / mismatches 0）⇒ formats **168 → 171**；`unif_load.cpp` 加 `UNIFBoardName()`，`unif.cpp` 解析 `mapper_no` 优先 Rust 板码（未迁板回落 registry 号；门禁锁 41 名与 registry 恒等 ⇒ 零行为变化）；② **P1-5b** 新 `src/rust/crates/fceux11-mapper/src/boards/mmc3/profiles.rs`：C++ `kProfiles[]` 的 74 行镜像（`Mmc3Profile` / `MMC3_PROFILES` / `profile_for`）+ 2 条锁（`the_cpp_profile_table_matches_the_rust_mirror` 直接解析 `mapper_mmc3_rust.cpp` 块并经 `.h` 常量解析，改 C++ 不重编也红；`the_profile_table_covers_every_mmc3_board_code` 集合 == `ALL_BOARD_CODES`）⇒ mapper **208 → 210**；G13 取「形式化」分支（删 C++ 表需 rev 7 或掩码回流，登记 P-final）；③ **新门禁** `mapper_unif_table_test`（ctest **76 → 77**：真实 `bmap[]` 158 名全命中 Rust 表 / flags 两查询一致 / 41 名板码 == registry 号 / 22 名未注册外部板计数冻结 / 覆盖冻结 63 / 哨兵 317 非 iNES 号 / 布局 static_assert）；④ 变异体 **8/8** 闭合（6 Rust + 2 C++ 重建）；⑤ 验证：构建 EXIT=0 · `ctest -LE perf` **77/77** · mapper **210/0** · formats **171/0** · f11qa **185+15/0** · license **680/58** · 四族指纹零漂移。**未迁板、未改 ABI 符号/版本号。** P1-0..P1-5 全部完成 ⇒ **P1 出口满足**（四族指纹与门禁读数逐字不变；跨家族契约变更已单独提交）。交付件：`docs/plans/FCEUX11-mapper全量Rust迁移-P1-5-UNIF板名表与profile形式化-2026-12-27.md`。 |
| **r11** | **2026-12-27** | **P1-4 完成：op 9/10 实装 + op 22/23 新增 + CheatRam 扩 cell**：① **显式推翻 op 9/10 的「保持拒绝」历史裁决**（业主「一次性做完 P1」授权覆盖，主计划 §八.4 的评审记录 = P1-4 交付件）；② Rust：`OpKind::SetupPrgMapping=22` / `SetupChrMapping=23` · 统一内存源 id（`MEM_WRAM=0` / `MEM_CELL_BASE=1` / `MEM_CHR0=254` / `MEM_NTARAM=255`）· `PlanOp` 构造器 5 个（`set_mirror_w` / `set_nta_mem` / `cheat_ram` / `setup_prg_mapping` / `setup_chr_mapping`）· 新测 `p1_4_op_encodings_are_frozen` · 编号/连续性扩到 1..=23 · `build.rs` 手写清单 +6 条 ⇒ mapper crate **207 → 208**；③ 编码：op 9 `a=四页字节`；op 10 `aux=源, a=offset, b=page|ram<<8`；op 13 `aux=源, a=pages|offset<<8, b=addr`（`aux=0,offset=0` 与旧编码逐字节同形）；op 22/23 `aux=chip, a=源, b=size|ram<<31`；④ C++：`Env`/`BridgeState` 加 `cells`/`cell_count`（`create_context` 借入 / `make_env` 前递 / `release` 清零）· `resolve_mem` 源解析（未知/越界/不允许的源一律硬错）· op 9/10 真实现（page>3、ram>1、高位非零均硬错）· op 13 扩到 cell + 偏移 · op 22/23 新 case（源 >255 硬错）· 6 条 `static_assert`；⑤ **新门禁** `mapper_op_p1_4_test`（37 断言：四源落地 / PPUNTARAM 位 / cheat 偏移 / chip 指针+size+ram / 桥 cell 接线 / 11 条硬错腿）⇒ ctest **75 → 76**；⑥ 变异体 **9/9** 闭合（M-F1 Rust 编号 / M-F2 打包位 / M-F3 op9 解包交换 / M-F4 op10 ram 丢弃 / M-F5 cell 错一格 / M-F6 cheat 丢偏移 / M-F7 op22 ram 解码 / M-F8 bridge 不前递 cells / M-F9 op10 page 校验）；⑦ 验证：构建 EXIT=0 · `ctest -LE perf` **76/76** · mapper crate **208/0** · f11qa **185+15/0** · license **680/58** · 四族指纹零漂移。**未迁板、未改 ABI 签名与布局、未改版本号。** 交付件：`docs/plans/FCEUX11-mapper全量Rust迁移-P1-4-op扩容与CheatRam-2026-12-27.md`。 |
| **r10** | **2026-12-27** | **P1-3 完成：全地址 PPU 事件 + 第二扫描线 hook 槽**：① Rust **零改动**（勘查证实 `is_known_event_kind` 已含 1|2|3|4；MMC3 `event_into` 对未知 kind 返回空 plan）；仅 ffi 事件入口文档补 kind 3/4 + 新测 `the_event_entry_passes_a_unmasked`（读 ffi.rs 事件体，必须直通 `board.event(kind, a, b, plan)` 且不得出现 `0x1FFF`）⇒ mapper crate **206 → 207**；② C++：`HookHolder` 加 `hb2` 槽 + `install_hb2`（写 `GameHBIRQHook2`）+ `release()` 清理（幂等、不碰外部钩子）；③ **新门禁** `mapper_event_hook2_test`（kind 3/4 接受 / kind 0、5、99 硬错 / 0x2ABC、0x3FFF 全地址被接受 / 常量互异 4≠1、3≠2 / hb2 独立性 / C++ 无 `0x1FFF` 掩码源扫描）⇒ ctest **74 → 75**；④ 变异体 **4/4** 闭合（M-D1 去掉 kind3 / M-D2 install_hb2 写错槽 / M-D3 release 漏清 / M-D4 事件入口掩码 a）；⑤ 验证：构建 EXIT=0 · `ctest -LE perf` **75/75** · mapper crate **207/0** · 四族指纹零漂移。**未迁板、未改 ABI 签名、未改版本号。** 交付件：`docs/plans/FCEUX11-mapper全量Rust迁移-P1-3-全地址PPU事件与hook2槽-2026-12-27.md`。 |
| **r9** | **2026-12-27** | **P1-2 完成：扩展音频 6 入口接线（rev 6 第二个被接线的入口）**：① Rust：trait `audio_fill` / `audio_neo_fill` / `audio_hi_fill` / `audio_hi_sync` / `audio_region_changed` / `audio_kill`（默认空）· ffi 6 入口真实现（`audio_out` 校验：null ctx 或 null out+count>0 → 硬错；count==0 空操作）· 测试改造/新增（`the_rev6_entries_are_wired_and_reject_a_null_context` / `the_rev6_audio_entry_points_do_not_touch_the_output_buffer` / **G14 源扫描** `audio_impls_stay_one_way_and_pure`）⇒ mapper crate **205 → 206**；② C++：共享桥新增薄 adapter `RustExpansionAudio`（实现 `fceu11::ExpansionAudio`）+ `engine_audio_end()` = `(SOUNDTS<<16)/soundtsinc`（LQ 传 `Wave`、HQ 传 `WaveHi`）；③ **`count` 语义定死**：legacy `FCEU11_ExpFill(count)` 的 count 是 `end&0xF` 子采样残余（非样本数）、HQ `hi_fill()` 无参 ⇒ adapter 统一传 **`end`**；LQ 板写 `out[v>>4]`、HQ 写 `out[v]`；④ **新门禁** `mapper_audio_entry_test`（6 条通道 + 错误路径 + buffer 未写 + adapter）⇒ ctest **73 → 74**；⑤ 调用点白名单二次演进：**7 个 rev6 入口各恰好 1 处**（全在 `mapper_rust_bridge.cpp`）；⑥ 哨兵断言退役：6 个音频入口的「not-wired」改为「null ctx 硬错」；⑦ 变异体 **4/4** 闭合（M-C1 回哨兵 / M-C2 null 静默成功 / M-C3 G14 违规 / M-C4 adapter 去掉调用）；⑧ 验证：构建 EXIT=0 · `ctest -LE perf` **74/74** · mapper crate **206/0** · 四族指纹零漂移 · byte-diff 176 案零漂移 · license 680/58。**未迁板、未改 ABI 签名、未改版本号。** 交付件：`docs/plans/FCEUX11-mapper全量Rust迁移-P1-2-音频入口接线-2026-12-27.md`。 [并行 B 线：音频锚此后另提交]。 |
| **r8** | **2026-12-27** | **P1-1 完成：CPU tick 入口接线（rev 6 第一个被接线的入口）**：① Rust：trait `MapperBoard::tick(&mut self, cycles: u32) -> bool`（默认 false）· `fceux11_mapper_tick` 真实现（null ctx → 硬错，绝不静默成功）· 2 条新测（tick 已接线 / **G13 源扫描** `tick_impls_stay_pure`）⇒ crate **203 → 205**；② C++：共享桥新增 `tick(BridgeState&, uint32_t)` + `apply_tick_result(int)`（`rc & IRQ_EXTERNAL → X6502_IRQBegin(FCEU_IQEXT)`，Rust 决定 / C++ 执行）· `#include "x6502.h"`；③ **新门禁** `mapper_tick_entry_test`（6 条断言，含 `apply_tick_result` 的 IRQ 断言腿）⇒ ctest **72 → 73**；④ 调用点守卫（G-R5）演进为**白名单**：tick 恰好 1 处（`mapper_rust_bridge.cpp`）/ 6 个音频 0 处；⑤ 哨兵断言演进：tick 的「not-wired」改为「null ctx 硬错」（正例移入新测）；⑥ **性能基线** `fceux11_bench_mapper_tick`：裸 **2.58 ns/call** · 桥 **4.99 ns/call**（P2 尺子 ≈ **33 ns/call** = 16.64 ms 帧的 2%）；⑦ 变异体 **4/4** 闭合（M-B1 回哨兵 / M-B2 G13 违规 / M-B3 null 静默成功 / M-B4 桥不执行 IRQ）；⑧ 验证：构建 EXIT=0 · `ctest -LE perf` **73/73** · mapper crate **205/0** · 四族指纹零漂移 · byte-diff 176 案零漂移 · license 680/58。**未迁板、未改 ABI 签名、未改版本号。** 交付件：`docs/plans/FCEUX11-mapper全量Rust迁移-P1-1-tick入口接线-2026-12-27.md`。 |
| **r7** | **2026-12-27** | **P3 族划分与并行执行协议定稿**（不改产品代码）：① 族划分由**生成器**产出（`scripts/mapper_audit/mapper_legacy_audit.py --families`）：141 个已注册 legacy 板文件 → **66 族**（最大 8 板/族），风险 **低 23 / 中 12 / 中高 6 / 高 25**，无锚 **64**；② **并行度判定**：P1 五步 **= 1**（共享文件密集）· P2 **1–2** · P3 **4–8**（族为单位）· 锚先行阶段红利最大 · P-final **= 1**；③ **文件所有权协议**：agent 独占 7 类 / 集成者独占 13 类 —— ⚠️ **op kind 与 handler id 是全局稀缺资源（撞号 = 静默错配）必须集中分配**；④ **隔离协议**：每 agent 一个 `git worktree`（生成头落在源树且 gitignored ⇒ worktree 隔离自动解决抢写）+ 独立 build dir（ninja 无锁）+ `CARGO_TARGET_DIR`；⑤ 交付物格式 + 四批派活顺序 + **五条红线**；⑥ 前置动作 **A1**：把共享的板级名单按族拆开（归 P1-5 子项，**不拆则并行收益归零**）。**未迁板、未改产品源码。** 协议件：`docs/plans/FCEUX11-mapper全量Rust迁移-P3-族划分与并行执行协议-2026-12-27.md`。 |
| **r6** | **2026-12-26** | **P1-0 完成：ABI rev 5 → 6 定档（Q3 的「单独提交、单独评审」件）**：① Rust：`ABI_REVISION` 5→6 · 新增 **7 个 rev 6 入口**（`tick` + 6 个扩展音频；**未接线时返回硬错哨兵 -1**，绝不静默成功）· 新增 **2 个事件 kind**（`EVENT_PPU_FULL`=3 全地址 PPU / `EVENT_SCANLINE2`=4 第二扫描线 hook 槽）· 新增 6 条锁测试（crate **197 → 203**）；② 生成头：`src/rust/build.rs` 的**手写** `#define` 清单同步（rev 号 + 2 kind + 3 状态码）——cbindgen 不覆盖、只有手写清单会漂移的地方；③ C++：新门禁 `mapper_abi_v6_test`（**7 条编译期签名锁 + 6 条常量锁 + 7 条哨兵断言 + buffer 未写断言 + 无调用点源码扫描 + 容量不扩容锁**）⇒ ctest **71 → 72**；④ 两处旧版号断言随 rev 6 同步（`mapper_reset_phase_test` / `mapper_p1_framework_test`）；⑤ **容量不扩容**：`aux` 不扩宽、handler id 仍止于 101、`MAX_CELLS` 24、`MAX_PLAN_OPS` 32（按 P0 需求表）⇒ **四族布局零变化**；⑥ 变异体 **6/6** 实跑闭合 —— 其中 M-A1 暴露了守卫缺陷（「C++ 静态断言在增量构建里不生效」，因生成头不被 ninja 跟踪）⇒ 追加 **Rust 侧生成头原型文本锁**；⑦ 验证：构建 EXIT=0 · `ctest -LE perf` **72/72** · license **680/58** · mapper crate **203/0** · 四族指纹逐字不变 · byte-diff 176 案零漂移。**未迁板、未接线、未改版本号；未 tag。**
> **后续（2026-12-27）**：P1-0 已 push（`4cd328d`）⇒ 本行的「未 push」已过时；CI 的 `f11qa` 绿 run **待复核**（本计划 §八.8 的门禁基线以 CI 机器上的读数为权威）。 |
| **r5** | **2026-12-26** | **P0 完成（清点 / 锚盘点 / 基线冻结）**：① 基线冻结实测（构建 EXIT=0 · `ctest -LE perf` **71/71** · license **680/58** · mapper crate **197/0** · f11qa **199/0**）；② 清点脚本 `scripts/mapper_audit/mapper_legacy_audit.py` 落地（两法交叉 + **6 条变异体自检全绿**），**本计划 r3 的 14 项头部读数逐字复现**；③ 逐板矩阵落 `docs/plans/FCEUX11-mapper全量Rust迁移-P0-逐板矩阵.md`（**200** 个已注册 legacy Init / **236** 条注册条目 × 13 维度）；④ **档位定案**（文件级 **A 76 · B 21 · C 44**，与粗筛 83 的 −7 已逐条核销）；⑤ **容量需求表**：handler 需求上限 **11** ⇒ **`aux` 不扩宽**、cells **23** ≤ 24、plan（上电路径口径）**6** ≤ 32 ⇒ **均不扩容**；⑥ **锚缺口**：141 个 legacy 板文件 **64 个无锚**（45%）、5 个扩展音频板只有 `vrc6` 有音频锚、UNIF 面 **0 个 `.unf` 夹具** ⇒ Q4「无锚板不得迁」是 P3 的主要前置工作量；⑦ 计数同步清单 10 项；⑧ 口径核定：`mapper 218` **计入全量（档 C）**、`116.cpp` **计入全量（档 A，建议与 MMC3 家族同批）**、13 个未注册 legacy Init 清单**逐字一致**；⑨ §1.3「未展开 helper」**已闭合：35/35 CPU 钩子纯净**；⑩ **§1.2 三处事实底座更正**（`public Cart` 子类 0 → **78/141 已用新式 `MapperEntry` + Cart 工厂** · EEPROM 2 → **1**（仅 `bandai`）· `GameHBIRQHook` 14 补写「只认安装点」口径）。**未改任何产品源码 / 注册表 / 版本号 / web；未迁板；未改 ABI。**
> **后续（2026-12-27）**：P0 与 P1-0 已随 r6 一起 push（`9f65730` / `4cd328d`）⇒ 本行的「未 push」已过时；未 tag。 P0 交付物：`docs/plans/FCEUX11-mapper全量Rust迁移-P0-清点与基线冻结-2026-12-26.md`。 |
| r3 | 2026-12-26 | 独立复核 agent 回执并逐条核对：修正 r2 因 `registry.cpp` **声明遮蔽定义**导致的 **mapper 406 误判**（iNES 回到 **94 / 141**）；统一 legacy 口径为「已注册」（141 文件 / 200 Init / 22,562 行，13 个未注册单列）；修正 `GameHBIRQHook` 安装数 14、`timestamp_ref` 真用户 3、mmc3 board code 74 + sentinel **306–316**、C ABI **14**、`PlanOp._pad`、`MasterRomInfo` 归属、`SetWriteHandler` 307、`golden_mapper` 154；删除「重状态仅 15/164」断言；新增 R12（清点脚本自身出错风险）。**仍未改代码、未构建、未跑门禁、未 push。** |

---

## 十、附录 A · 终值读数（r3）

- **iNES**：236 行（含 1 sentinel）⇒ Rust **94** / legacy **141**。
- **UNIF**：158 行 ⇒ Rust **63** / legacy **95**。
- **legacy Init 定义 213**：已注册 **200** + 未注册 **13**；已注册 legacy 板文件 **141** 个 / **22,562 行**。
- **IRQ 形态（141 文件）**：CPU tick **35** · 仅 hblank **11** · 无 IRQ 钩子 **95**；`GameHBIRQHook` 实际安装 **14**。
- **硬特征文件 20**：`68,69,80,90,96,bandai,cheapocabra,coolgirl,dance2000,datalatch(218),inx007t,ks7037,mmc2and4,mmc5,n106,sachen,unrom512,vrc6,vrc7,yoko`；其中 **12** 个不在 CPU tick 集合内；**C1 ∪ 硬特征 = 47**。
- **档 A 候选 83**（无 IRQ 钩子 + 无硬特征）——完整清单属 P0 交付物（此处不列，避免粗筛被当结论）。
- **CPU 钩子 37 个**：34 纯计数 + IRQ；例外 `90:CPUWrap`（helper 仍纯计数）、`bandai:BarcodeIRQHook`（委托 + 条码）、`vrc6` 的 `nullptr`（清钩子）。
- **框架**：op 1–21（9/10 被拒，22/23 不存在）· handler id 0..101 / 255 · `MAX_CELLS` 24 · `MAX_PLAN_OPS` 32 · ABI rev 5 · C ABI **14** 符号 · 事件 2 种 · hook 变体 3 · mmc3 board code **74**（sentinel 306–316）。

---

## 十一、附录 B · 术语与变异测试纪律

沿用外部 MMC3 计划 §十六（r6 起生效）：

| 概念 | 术语 |
|---|---|
| 这套做法 | **变异测试（mutation testing）** |
| 一次单点注入 | **变异体（mutant）** |
| 变异体必须让断言变红 | **杀死（kill）** |
| 被杀死 / 总数 | **变异得分（mutation score）** |

硬性纪律：① 每条新断言 / 新门禁至少配一个变异体并登记（注入点 + 预期红点）；② 变异体必须单点，红点与登记不一致先修断言；③ 必须实跑（注入 → 红 → 还原 → 绿）；④ 未做变异验证的断言视为未覆盖；⑤ 清单随批次走，收口记「已验证 / 待验证」。工具对应 `cargo-mutants`，本项目手工注入（须逐字对齐红点）。
