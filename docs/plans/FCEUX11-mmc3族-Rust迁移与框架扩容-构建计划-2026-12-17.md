# FCEUX11 — MMC3 家族 Rust 迁移与 mapper 框架扩容 · 构建计划

> **STATUS：立项（2026-12-17，r1）→ r2（Q1）→ r3（Q2）→ r4（2026-12-17，业主授权逐项裁决 Q3–Q7）** —— **未写任何实现代码；版本号未动；未 push / 未 tag / 未发版。**
>
> **r2 裁决**：**Q1 = B（两段式）** —— 本计划迁 `mmc3.cpp` 内 **41 个 Init**；外部 26 个板文件**另立计划**。
> ⚠️ **r2 同时更正 r1 的一处设计错误**：r1 写的「C++ 薄访问外壳（只做寄存器读写与计划转发、不含映射决策）」**在技术上不成立** ——
> 外部板的 `pwrap` / `cwrap` / `mwrap` 本身就是 C++ 映射决策（部分还读总线、写 WRAM，如 `M45Write` / `M45Read`），不迁移它们就做不出纯转发外壳。
> 因此 B 的真实形态是 **双路径并存**：41 个已迁板走 Rust；**28 个外部文件继续走原样保留的 legacy 内核**。
> 后果：**本计划删不掉共享内核**，「整族清零」推迟到外部板迁移计划 —— 判据①的偏离已显式登记（§2.1 / §七 R12 / §八）。
>
> **r3 裁决**：**Q2 = a（事件通道进 Rust）** —— IRQ 状态机（`IRQCount` / `IRQLatch` / `IRQa` / `IRQReload` / `isRevB`）与扫描线事件由 Rust 持有；
> C++ 只持 hook 并施加 IRQ。连带影响：op kind 20 / 21 与 `fceux11_mapper_event` 由可选升为**必需**；§A.3 第 7 / 8 条档位由「若迁」改为**必须**；
> Q2-b（IRQ 计数留 C++）**已否决** —— R2 的缓解因此不得再包含「自行退回 Q2-b」，超预算只能停并请业主重新裁决。
> 另补一条此前被忽略的强锚：`blargg_manifest` 的 `mmc3_irq_1..6` **不在** known_fail（当前通过）⇒ 迁移后必须继续通过。
>
> **r4 裁决（业主授权逐项裁决 Q3–Q7 + 附带 D1 / D2，全部按推荐项通过）**：
> **Q3 = a** 容量 16 → 32（否决拆多段 / 组合原语）· **Q4 = a** 通用 N 格 cells（上限 24；`latche` / `dipswitch` 特例保留）·
> **Q5 = a** 跨载入泄漏逐字复刻，**实现形态 = 进程级共享 cell**（Rust 拥有 `mmc3opts` / `isRevB`，legacy 侧访问**同一地址** —— 否则双路径行为不一致）·
> **Q6 = b** 只做 A/B 量化 + advisory（建议预算 ≤ +2%，待实测校准），**不新增硬门禁** · **Q7 = b** 不动版本号、不 push / 不 tag / 不发版 ·
> **D1 = b** 掩码改写留 C++ Init · **D2** kind 9 / 10 继续拒绝并登记（现有 `SetMirror` 足以表达 `setmirror(MI_0 + n)`）。
> 新增风险 **R13**（进程内历史依赖 ⇒ 测试顺序敏感）；**至此 Q1–Q7 全部已裁决**。
>
> **选型结论**：下一组迁移 = **MMC3 家族**（`src/boards/mmc3.cpp` 的 41 个 `*_Init` + 其共享内核）；
> **mapper 框架扩容（ABI rev 4 → 5）作为 P1 前置阶段一并落地**。
>
> **为什么必须带框架扩容**：框架化计划 §十一 判据表已写明 MMC3 需要「定时通道（A12 边沿 / 扫描线 IRQ）+ 事件相位（IRQ 调度）」，
> 而 Rust 今天不读总线、不持函数指针、不调度 IRQ，按现有 `Plan` 硬塞必返工。本次取证进一步确认还缺：
> **4 个映射 op**（`setchr1r` / `setchr2` / `setchr4r` / `setprg4r`）· **计划容量**（power 计划 22–26 op > `MAX_PLAN_OPS = 16`）·
> **多块 ex-state 共享机制**（今天只有 `latche` + `dipswitch` 两格）· **板级输入字段**（`CRC32` / `UNIFchrrama` / `PRGsize[1]` / `CHRsize[1]` / 显式 prg·chr·wram·battery）。
>
> **坐标口径**：`main` @ `0cab6b9`（v2.1.3 收口 + 站点文案），**2026-12-17 读码实测**。
> ⚠️ **本计划的「实测」= 只读读码 / 文本统计，未构建、未运行任何 ctest 或 cargo。** 标注「待 P0 复核」的条目
> 必须由 P0 逐条确认后才能作为冻结基线；**不要把本计划的读数直接当门禁基线用**。
>
> **前序成果**：mapper 0（v2.1.0）· datalatch 4 板（v2.1.1）· datalatch 整族 + 框架化（v2.1.2）·
> addrlatch 整族 + 框架五维扩展（v2.1.3）。范式与判据来源：
> `docs/history/plans/FCEUX11-mapper-Rust移植框架化-构建计划-2026-12-12.md`（§十一 判据表）·
> `docs/history/plans/FCEUX11-addrlatch族-Rust全量移植-构建计划-2026-12-14.md`（§八 登记的后续家族顺序）。

---

## 〇、定位与范围

| 编号 | 目标 | 现状（2026-12-17 读码） |
|---|---|---|
| **G1** | **MMC3 共享内核迁到 Rust**：寄存器组（`DRegBuf[8]` / `MMC3_cmd` / `A000B` / `A001B` / `EXPREGS[8]` / `kt_extra`）、IRQ 计数器（`IRQCount` / `IRQLatch` / `IRQa` / `IRQReload`）、`FixMMC3PRG` / `FixMMC3CHR` 的映射决策全部由 Rust 持有 | 全在 `src/boards/mmc3.cpp`（1866 行），并经 `mmc3.h` / `mapinc_mmc3.h` 导出给 **28 个** 外部 `.cpp` |
| **G2** | **框架扩容（前置）**：4 个缺失映射 op · 计划容量 · 多块状态单元 · 板级输入字段 · **定时/事件通道（r3 = a 已定，IRQ 状态机归 Rust）** · 分派加性化 · 共享桥模板 | 15 个 op kind · `MAX_PLAN_OPS = 16` · 共享单元仅 `latche` + `dipswitch` · `ABI_REVISION = 4` · 三个桥约 60% 重复 |
| **G3** | **parity-first**：映射结果、读写窗口、IRQ 时序、存档标签与顺序、电池行为逐字节等价 | 基线待 P0 冻结（既有锚资产见 §1.7） |
| **G4** | **范围（r2 已裁决 = B 两段式）**：本计划迁 `mmc3.cpp` 内 41 个 Init；28 个外部文件继续走 legacy 内核，另立计划清零 | **双路径并存**；共享内核本计划**不删**（判据①偏离，见 §2.1） |
| **G5** | **不扩到别的家族**：MMC1 / MMC2&4 / MMC5 / sachen / bandai / VRC* / N106 本计划一律不动 | 理由与后续顺序见 §1.10 |

**成功长什么样**：

1. **已迁的 41 个板**在 `mmc3.cpp` 内不再有映射决策代码，只剩蹦床、注册与必须留在 C++ 的引擎接线；legacy 内核仅服务 28 个外部文件（过渡岛，另立计划清零）；
2. 框架能表达 MMC3 的全部需求，且**新族接入不再需要改编排代码**（分派加性化）；
3. 25 个既有 `golden_mapper/*.bin` 零漂移、`mapper_byte_diff` 175 案零漂移、**12 条冻结的 blargg MMC3 失败逐字不变**、`mapper_load_test` 的 A1/A2/A5 锁全绿；
4. 事件通道与状态单元落地后，MMC1 / MMC2&4 / bandai / VRC* / MMC5 的前置门槛同步解除 —— 这是本计划最大的宏观收益。

### 0.1 parity-first（不可协商的底线）

沿用 addrlatch 计划 §0.1 的口径：MMC3 有多处「看起来像 bug」的 legacy 行为，**一律逐字复刻、只登记不改**。
本次取证已确认两条**跨载入泄漏**：`mmc3opts` 只 OR 从不清零（`mmc3.cpp:80,374,382`）、`isRevB` 静态默认 1 且仅 12 / 114 置 0 不恢复（`:101,485,857`）。
Rust 每上下文独立会改变「同进程二次装载」的行为，**必须显式裁决**（Q5），不能默认修正。

---

## 一、事实底座（2026-12-17 读码实测；逐条坐标见 §十 附录 A）

### 1.1 家族规模与注册状态

- `src/boards/mmc3.cpp` **1866 行**（addrlatch 计划 §八 写的「1612 行」已过期）；**41 个 `*_Init`**（不含 `GenMMC3_Init`；另一路统计为 42，**差 1 待 P0 复核**）。
- 覆盖 **31 个 iNES 号**（`GN45_Init` 一函数占 361 / 366 两号）+ **16 个 UNIF 板名**；**UNIF-only = 11 个 Init / 13 个板名**（`UNLMaliSB` / `TBROM` / `TEROM` / `TFROM` / `TGROM` / `TKROM` / `TLROM` / `TSROM` / `TLSROM` / `TQROM` / `HKROM`）。
- 同族但 Init **不在** `mmc3.cpp`：`Mapper199_Init`（`199.cpp:89`）、`UNLSL12_Init`（`116.cpp:320`）；另有 26 个含 `mapinc_mmc3.h` 的板文件共 **32 个 Init**（121 / 158B / 187 / 189 / 208 / 411120-C / 603-5052 / 830118C / 8237×2 / 8in1 / hp10xx / h2288 / fk23c×2 / F-15 / et-4320 / et-100 / kof97 / BMW8544 / coolboy×3 / sa-9602b / bs4xxxr×3 / sheroes / sl1632 / super24 / t-227-1）外加 `a9746.cpp` 的 `UNLA9746_Init`。
- **全族 `*_Init` 合计约 75**（`mmc3.cpp` 41 + 外部 34）。

| 组 | 名单 | 证据 |
|---|---|---|
| 已注册（`mmc3.cpp` 内 28 条） | 4 · 12 · 37 · 44 · 45 · 47 · 49 · 52 · 74 · 76 · 114 · 115 · 116 · 118 · 119 · 165 · 191 · 192 · 194 · 195 · 198 · 199 · 205 · 245 · 249 · 250 · 254 · 406 | `mmc3.cpp:1739-1861`（`kMmc3Register` … `kMapper76Register`） |
| 已注册（外部文件 6 条） | 121 · 187 · 189 · 176 · 123 · 14 | `121.cpp:135` · `187.cpp:90` · `189.cpp:50` · `fk23c.cpp:301` · `h2288.cpp:76` · `sl1632.cpp:113` |
| 未注册（命中 `kUnregisteredBoardPowerMappers` 48 号名单的 13 个） | 134 · 196 · 197 · 208 · 215 · 219 · 238 · 258 · 259 · 260 · 268 · 361 · 366 | 名单 `tests/f11qa/boards/mapper_load_test.cpp:292-300`；对应 Init `mmc3.cpp:974/1169/1221/1337` · `208.cpp:73` · `8237.cpp:156` · `a9746.cpp:70` · `603-5052.cpp:39` · `158B.cpp:66` · `F-15.cpp:57` · `hp10xx_hp20xx.cpp:165` · `coolboy.cpp:485` |
| 未注册（UNIF-only） | 全部 11 个 UNIF-only Init + 外部 UNIF 板（411120-C / 8237A / 830118C / 8-IN-1 / DRAGONFIGHTER / BS-400R / BS-4040R / 10-24-C-A1 / 81-01-31-C / KOF97 / SA-9602B / SHERO / Super24in1SC03 / T-227-1 / COOLBOY / MINDKIDS / FK23CA 等） | 全仓 `UnifMapperEntryRegister` 目前只有 `addrlatch.cpp:147-159` 与 `datalatch.cpp:496/500` |

计数：**已注册 iNES 号 34 / 未注册 iNES 号 13**（与 48 号名单交集）。

### 1.2 耦合面（决定 Q1 范围裁决的关键事实）

- `#include "mapinc_mmc3.h"` **27 个文件**（26 板文件 + `mmc3.cpp`）；`#include "mmc3.h"` **29 个文件**；**并集 29 个 `.cpp`**。另 `src/cart_class.cpp:28` 含 `boards/mmc3_cart.h`、`registry.cpp:38` 含 `mmc3_variants_carts.h`。
- **`mmc3.cpp` 之外的 28 个 `.cpp` 全部依赖它的导出**：27 个调 `GenMMC3_Init`；约 **40 个文件**直接引用 `MMC3_CMDWrite` / `MMC3_IRQWrite` / `FixMMC3PRG` / `FixMMC3CHR` / `GenMMC3Power` / `pwrap` / `cwrap` / `EXPREGS` / `DRegBuf` / `MMC3_cmd`。
- 按用法分组（逐文件表见 §A.2）：① 只读写寄存器、不换 wrap（603-5052 / a9746 / kof97）；② 换 1 个 wrap（158B / 189 / 208 / F-15 / h2288 / sa-9602b / sheroes / sl1632）；③ 换 2–3 个 wrap（其余 16 个板文件）；④ 只调 `GenMMC3Power` / `MMC3RegReset`（`mmc3_base_cart.cpp`）。
- **唯一例外 `116.cpp`**：只含 `mapinc_bus.h`，自带 `mmc3_regs` / `IRQCount`（`116.cpp:42-44,284`），仅通过 `mmc3.cpp:1692` 的 `Mapper116Cart::on_power` → `UNLSL12Power()` 与 `mmc3.cpp:1790` 的注册条目耦合。
- **结论（r2 已裁决）**：只迁 `mmc3.cpp` 而不动外部文件 ⇒ 共享内核无法删除。**Q1 = B 两段式** ⇒ 本计划接受「双路径并存 + legacy 内核保留」，判据①（整块删除一套 C++ 机制）在本计划内**不成立**，由外部板迁移计划补偿（见 §2.1）。

### 1.3 共享内核导出面（`mmc3.h`，49 行）

- 变量：`MMC3_cmd`(:23) · `mmc3opts`(:24) · `A000B`(:25) · `A001B`(:26) · `EXPREGS[8]`(:27) · `DRegBuf[8]`(:28) · `IRQCount` / `IRQLatch` / `IRQa`(:31-32) · `IRQReload`(:33)
- 函数指针：`pwrap`(:36) · `cwrap`(:37) · `mwrap`(:38)
- 函数：`GenMMC3Power`(:40) · `GenMMC3Restore`(:41) · `MMC3RegReset`(:42) · `FixMMC3PRG`(:43) · `FixMMC3CHR`(:44) · `MMC3_CMDWrite`(:45) · `MMC3_IRQWrite`(:46) · `GenMMC3_Init`(:48)
- **未声明但已定义**：`WRAM` / `WRAMSIZE` / `CHRRAM` / `CHRRAMSIZE`（`mmc3.cpp:71-76`）· `kt_extra`(:70) · `m114_perm[8]`(:813，`h2288.cpp:25` 手工 `extern`) · `GenMMC3Close`(:356，static)

### 1.4 框架差距（必须档；13 条全表见 §A.3）

| # | 缺口 | 证据 | 影响 |
|---|---|---|---|
| 1 | 缺 4 个映射 op：`setchr1r` / `setchr2` / `setchr4r` / `setprg4r` | `mmc3.cpp:795,1044,1063,1082,1100,1259` / `:783,1216,1218` / `:987` / `:1117` | 现有 15 个 kind 无法表达 |
| 2 | **计划容量不足**：任何 MMC3 板的 power 计划 22–26 op > `MAX_PLAN_OPS = 16` | `plan.rs:18` · `mapper_rust_exec.cpp:93-96` | 超界直接 `PlanFull`(-4) 硬错 |
| 3 | 多块 ex-state 共享机制缺失（`REGS` / `CMD` / `A000` / `A001` / `IRQR` / `IRQC` / `IRQL` / `IRQA` / `EXPR`(1–5) / `KTEX` / `CMDI` / `PPUC` / `CHRR` / `WRAM`） | `mmc3.cpp:88-98,387,489,533,573,648,684,731,776,862,909,980,1038,1293,1343,1369,1459,1497,1505` | 今天只有 `latche`(1–2B) + `dipswitch`(1B) 两格 |
| 4 | 板级输入字段缺失：`CRC32`（选 hook / mapper 4 的 `ws = 0`）· `UNIFchrrama` · `PRGsize[1]` / `CHRsize[1]` · `GenMMC3_Init` 的显式 prg·chr·wram·battery · 掩码改写 `PRGmask8` / `CHRmask1` / `CHRmask2` | `mmc3.cpp:362,369-371,326,579,596,1349,394-401,444,1249,1258` | `MapperSpec`（32B）无这些字段 ⇒ 改布局 ⇒ ABI 递增 |
| 5 | **定时/事件无入口**：`GameHBIRQHook`（`MMC3_hb` / `*_KickMasterHack` / `*_PALStarWarsHack`）· `PPU_hook`（`TKSPPU` / `M165PPU`）· `X6502_IRQBegin` / `X6502_IRQEnd(FCEU_IQEXT)` · `g_cpu.scanline()` / `scanline_ref()` | `mmc3.cpp:255-256,269,227,276-290,394-401,833,917-922,1013-1021,1031,1496,1504` | 判据表已点名；**r3 裁决 = a 后为必须项**（IRQ 状态机归 Rust） |
| 6 | 装空读 handler（`SetReadHandler(...,0)` → `ANull`，mapper 49）无法表达 | `mmc3.cpp:722` · `fceu.cpp:304-305` | `InstallRead` 的 aux=0 固定解析为 `CartBR` |
| 7 | 分派非加性：`create` 里 `board == 0` → NROM，否则先 `Latch::new` 再 `AddrLatch::new`；新族必须改 `enum Board` 与 create / power / write / reset / resync / snapshot 的每个分派臂 | `ffi.rs:201-222` | 每加一族都要改编排代码（宏观成本） |

**可留 C++ 侧（不阻塞）**：chip 分配与 `FCEU_MemoryRand` 填充 · `addSaveGameBuf` · `AddExState` 注册 · `GameHBIRQHook` / `PPU_hook` 的生命周期 · 读开放总线（`g_cpu...DB`）与读 Rust 单元的读 handler（沿用 addrlatch 的 handler-id + `Env` 表模式）。

### 1.5 op 容量实测估算

- 单次 `FixMMC3PRG` + `FixMMC3CHR` = 4 + 8（+1 `mwrap` 的 `setmirror`）= **12–13 op**；单次写命令（如 `M37Write` / `M134Write`）≤ 16，刚好不超。
- **任何 MMC3 板的 power 计划 22–26 op**：最坏 195 / 198 ≈ 26；114 / 12 / 250 / 406 / 254 / 196 ≈ 24–25；`MMC3RegReset` 单独 13 op（≤ 16）。
- 现有硬约束：`MAX_PLAN_OPS = 16`（`plan.rs:18`）、`Plan` 数组字面量 16 + `mapper_rust_exec.cpp:93-96` 的 `static_assert`、超界 `PlanFull` 硬错。

### 1.6 三个桥的重复量化（共享桥模板的依据）

| 文件 | 行数 | 模板化（估） | 家族特有 |
|---|---|---|---|
| `src/mapper0_rust.cpp` | 223 | ~140 | spec 填 bank counts；NROM power/close/snapshot 16B |
| `src/mapper_latch_rust.cpp` | 341 | ~170 | `RustLatchWrite`（读总线）· NES 2.0 两条分支注册 · snapshot 17/16 两态 |
| `src/mapper_addrlatch_rust.cpp` | 376 | ~180 | 5 个读 handler + 写 handler · `DIPSW` 注册 · `info->Reset` · **另有一份与 `kReads` 表重复的 `addr_latch_read_handler` 开关（`:224-241`）** |

共同块：live-context 全局量 · `make_env` 骨架 · `MapperSpec` 11 字段填充 · `test_inject_init_failure` + create 错误处理 · `ReleaseContext` · Power thunk · Close no-op · StateRestore（resync）· `Cart::on_power` / `save_mapper_state` 包装。**约 60% 是同一模板**。

### 1.7 既有锚资产（MMC3 是已迁家族之外锚最厚的）

| 资产 | 读数 | 证据 |
|---|---|---|
| `golden_mapper/*.bin` | MMC3 家族 **25 个**：`mmc3.bin` 体长 **17**（文件 33B），其余 24 个体长 **16**（文件 32B）；**缺 134 / 191 / 196 / 197**；GN45(361/366) 与 UNIF 板无金标 | `Mmc3Cart::save_mapper_state()` `mmc3.cpp:1618-1637`（`reserve(17)`）· 其余走 `MapperStrategyA` 16B |
| `mapper_byte_diff` | 175 条表中 MMC3 家族 **40 条 / 25 个去重名**（15 个名在 step-5 与 step-9.5 各出现一次：114 / 115 / 118 / 119 / 165 / 192 / 194 / 195 / 198 / 205 / 245 / 249 / 250 / 254 / 406） | `src/rust/crates/f11qa/src/runner/mapper_byte_diff.rs:722,727` |
| 冻结的 blargg 失败 | **12 条**（`mmc3_1..6` + `mmc3_v2_1..6`，错误码 0x03 / 0x02 / 0x04 / 0x09 / 0x02 / 0x02 各两条），全部 `eventually_pass: true` / `runppu: false` | `tests/fixtures/blargg_known_fail.json:196-289` |
| blargg 清单 | `category: mmc3` **18 条**（上述 12 条 + `mmc3_irq_1..6`，后者**不在** known_fail） | `tests/fixtures/blargg_manifest.json:999-1158` |
| F11QA 用例 | `kgmqa-035` / `036`（advisory · `pending-vendor`）· `kgmqa-069` / `075`（`vendored`）—— 4 条在冻结基线中均为 true | `tests/fixtures/f11qa_baseline_frozen.json:40-41,74,80,133-134,163,169` · `tests/tests.json:953,992,2316,2544` |
| `mapper_load_test` 里的 MMC3 锁 | A2（18 板 power）· A1（reset）· A5（PRG-RAM） | `mapper_load_test.cpp:624-740` / `:914-1135` / `:1342-1510` |
| 其他既有覆盖 | `ppu_frame_diff_test.cpp:54` · `cart_class_test.cpp:158` · `mapper_reset_test.cpp:18` · `golden_savestate_hashes.json:14` · `fixtures/golden_hashes.json:14` | — |
| 专项调查资产 | `docs/history/surveys/mmc3/stepA_investigation_2026-08-04.md`（12 条 FAIL 分型 + 两次修复尝试）· `FCEUX11_MMC3_PROBE` 探针（`mmc3.cpp:40-60,220-228,250-289`，默认静默） | — |

⚠️ **没有任何独立的 mmc3 专项测试文件**（`tests/f11qa/boards/` 下无）；MMC3 的行为锁分散在上面各项里。

### 1.8 门禁基线（**待 P0 复核**；本计划未构建、未运行）

| 门禁 | 读数 | 口径 |
|---|---|---|
| `add_test` 总数 / `-LE perf` | **68 / 67** | `tests/CMakeLists.txt` 文本统计；仅 `bench_tolerance_test`（`:691-697`）带 `LABELS perf`；CI 跑 `ctest -LE perf`（`.github/workflows/f11qa.yml:387-395`）。**条件块下实际生成数待构建确认** |
| `fceux11-mapper` 的 `#[test]` | **131** | 12 个 `.rs` 静态计数（ffi 28 · latch/mod 33 · nrom 15 · addrlatch/mod 15 · plan 13 · lib 7 · latch/profiles 7 · state 6 · core 4 · dipswitch 3） |
| `mapper0_golden_test` | 8 用例 / **64** 断言 | 2 ROM × 4 `RAMInitOption`，每例 8 断言 |
| `mapper_latch_golden_test` | **40** 用例 / **615** 断言 | 16 条 legacy 锚 + 24 条 P3 回归基线；615 来自 JSON `_comment` 自证 |
| `mapper_addrlatch_golden_test` | 5 板 / 约 47 断言（**推导值**） | `mapper_addrlatch_golden_test.cpp:68-74,120-210` |
| `mapper_addrlatch_fingerprint_test` | 18 板 / 162 步 | `golden_addrlatch_fingerprint.txt` |
| `unif_load_test` | 31 处 `check(` | `unif_load_test.cpp:29-47,319-413` |
| `mapper_load_test` | 主装载表 10 例 + 约 20 项附加检查 | `mapper_load_test.cpp:29-43,1886-2024` |
| `golden_mapper/*.bin` / `tests/fixtures/mapper_*.nes` | **152 / 196** | 目录实测 |

### 1.9 既有文档与代码的偏差（P0 必须逐条订正，别照旧文档做）

1. `mapinc_mmc3.h:20` 注释称「68 MMC3-derived mappers」；实测包含该头的只有 **27 个文件**，全族 `*_Init` 约 **75** 个 —— **68 无法对账**，口径待查。
2. `mmc3.cpp:22-25` 顶部注释只列 19 个 iNES 号，漏 37 / 76 / 134 / 191–198 / 406 与全部 UNIF 板。
3. `mmc3_base_cart.h:24-34` 写「24 MMC3-derived iNES mappers」，枚举漏 191 / 199。
4. `mmc3_variants_carts.h:24-40` 声称映射「verified against mmc3.cpp」，但 199 → `199.cpp:89`、116 → `116.cpp:320`。
5. `mmc3_cart.h:17-39` 注释仍描述 Strategy A 经函数指针委托，实际 `mmc3.cpp` 已直接调 `M4Power()`。
6. `tests/tests.json:638` 标题写「169 mapper」，实测 175 条表 / 158 去重名 / 152 个金标。
7. `AGENTS.md` 写 datalatch 指纹「15 用例 / 236 断言」，当前文件实为 **40 / 615**。
8. addrlatch 计划 §八 写 `mmc3.cpp` 「1612 行」，实测 **1866 行**。

### 1.10 备选家族对比（为什么下一组选 MMC3）

| 家族 | 板数 | 共享机制可删性 | 定时 / IRQ / PPU hook / 音频 / timestamp | 外部耦合 | 结论 |
|---|---|---|---|---|---|
| **MMC3** | `mmc3.cpp` 41 Init（31 iNES + 16 UNIF 名）+ 外部 34 Init | **最大**，但需连 28 个外部文件一起动 | 每扫描线 `GameHBIRQHook` 必需 · `PPU_hook`（165 / TKSROM / TLSROM）· **无扩展音频** · `timestamp()` 只出现在探针日志 | 28 `.cpp` 依赖 / 约 40 引用 | **选它**：价值最高、锚最厚，且它的框架缺口正好是解锁其余全部家族的钥匙 |
| MMC1 | 17 Init（4 iNES + 10 UNIF，3 个未映射） | 大且可删 | **连续写检测 + `g_cpu.timestamp_ref()`**（`mmc1.cpp:199-216`）· `NWCIRQHook`（`:297-336`） | 5 | 排在 MMC3 之后（同样需要事件通道） |
| sachen | 15 Init（15 iNES + 15 UNIF） | 中等、呈子族（S74LS374N/NA · S8259A-D · SA* · TCU01/02/TCA01） | **无** | 3 | **框架今天就能接**，但价值与锚厚度远低于 MMC3；登记为「框架扩容完成后的低风险批次」 |
| MMC2&4 | 2 iNES | 小 | **`PPU_hook` 必需**（`mmc2and4.cpp:119,128`） | 2 | 需事件通道，板数太少 |
| MMC5 | 1 iNES + 4 UNIF | 大 | 扫描线 IRQ · PPU 读写 hook · **扩展音频** | 4 | 三个维度齐上，风险最高，排最后 |
| bandai | 4 iNES | 中 | `BandaiIRQHook` | 2 | 需事件通道 |
| VRC6 / VRC7 / VRC2&4 / N106 | 2 / 1 / 5 / 2 | 中到大 | IRQ hook（全部）· 扩展音频（VRC6 / VRC7 / N106） | 2–6 | 需事件通道 + 音频通道 |
| unrom512 / 235 | 1 / 1 | 小 | 无（unrom512 有 bus conflict） | 3 / 2 | 一次性板，按判据表**不迁** |
| `simple_carts.h` | 95 个空壳 Cart 类 | **不是行为共享机制**（73 个文件 include 的注册胶水） | 无 | 73 include | 删它只是搬空壳，**不满足门槛①** |

**判据复核（框架化计划 §十一）**：① 迁完能整块删掉一套 C++ 机制 —— MMC3 的机制最大，但 **r2 裁决为两段式后本计划删不掉它**（判据①偏离，补偿承诺 = 外部板迁移计划，见 §2.1 与 §八）；② 独立锚 —— MMC3 有 25 个金标 + 40 条 byte-diff + 12 条冻结 blargg 失败 + 4 条 kgmqa，是已迁家族之外最厚的；③ 边际成本 —— 本计划把框架扩容集中在 P1 一次性做完，后续家族（MMC1 / MMC2&4 / bandai / VRC* / MMC5）复用同一套事件通道与状态单元，**摊薄后单板边际成本不高于已迁家族**；④ 一次性板与 `simple_carts.h` 明确不迁。

---

## 二、架构裁决

### 2.1 范围与拓扑（Q1 的三个选项）

单一拓扑原则沿用框架化计划 §三：**迁到 Rust 的板一律注册**（iNES 走 `MapperEntry` + Rust Cart，UNIF-only 走 `UnifMapperEntryRegister`）；
未注册名单 `kUnregisteredBoardPowerMappers` 与 `mapper_load_test` 的 A1/A2 语义必须同步。

| 选项 | 范围 | 优点 | 代价 |
|---|---|---|---|
| **A · 整族一次清零** | `mmc3.cpp` 41 Init + 外部 34 Init（约 75 Init / 29 个文件） | 符合「不留 legacy 岛」原则；共享内核可整块删除 | 体量与风险超出单计划可控范围；kill criterion 无法区分「框架设计错」与「板多没迁完」 |
| **B · 两段式（r2 已裁决）** | 本计划迁 `mmc3.cpp` 内 41 个 Init；**28 个外部文件继续走原样保留的 legacy 内核**（双路径并存）；外部 26 个板文件**另立计划**清零 | 框架扩容与族内迁移的风险可分离；mapper 4 等 41 板拿到 Rust 实现 | **本计划删不掉共享内核**（判据①偏离）；legacy 静态量与 Rust ctx 两套状态并存；需业主对「不留 legacy 岛」作**显式豁免** |
| **C · 只迁有金标的 25 个号** | 最小风险 | 明确违反原则；13 个未注册号与全部 UNIF-only 板继续走 legacy | 共享内核仍删不掉 ⇒ 收益归零 |

**r2 裁决 = B**（A 与 C 未采纳）。

⚠️ **r1 的「薄外壳」表述被 r2 更正**：外部板的 `pwrap` / `cwrap` / `mwrap` 是它们自己的 C++ 映射决策（部分还读总线、写 WRAM），
在不迁移这些板的前提下**无法**把它们变成「只转发计划的外壳」。因此 B 的真实形态是：

- **已迁路径（41 个 Init）**：Rust 拥有寄存器组、wrap 数学（profile / sync）、IRQ 与状态单元；C++ 侧只剩蹦床、注册与引擎接线。
- **legacy 路径（28 个外部文件）**：`GenMMC3_Init` / `GenMMC3Power` / `MMC3RegReset` / `FixMMC3PRG` / `FixMMC3CHR` / `MMC3_CMDWrite` / `MMC3_IRQWrite` 与全部共享静态量、`pwrap` / `cwrap` / `mwrap` **原样保留**；`mmc3.h` / `mapinc_mmc3.h` 的导出**不动**。

**判据①偏离登记**：框架化计划 §十一 的总口径是「迁完之后能整块删除一套 C++ 机制」。B 方案下**本计划删不掉** `mmc3.cpp` 的共享内核，
因此本计划的收益改为：① 41 板（含 mapper 4）拿到 Rust 实现与框架扩容；② 外部板迁移计划立项（§八 登记项 5，作为补偿承诺）；
③ 双路径期间的行为等价由守卫与门禁钉住。

**两条硬约束（r2 生效）**：① 41 个已迁 Init **不得**调用 `GenMMC3_Init` / `pwrap` / `cwrap` / `mwrap` / `FixMMC3PRG` / `FixMMC3CHR` / `MMC3_CMDWrite` / `MMC3_IRQWrite`（G7 守卫）；
② legacy 内核的调用方**恰好只剩** 28 个外部文件 —— 多一个说明有板漏迁，少一个说明有外部板被误改（G7 计数守卫）。

### 2.2 事件通道（定时 / 事件 plan 语义 —— 本计划的核心设计）

**需求面**（`mmc3.cpp`）：每扫描线 `GameHBIRQHook`（`MMC3_hb` / `MMC3_hb_KickMasterHack` / `MMC3_hb_PALStarWarsHack`，`:276-290,394-401`）·
`PPU_hook`（`TKSPPU` 改镜像 `:917-922`；`M165PPU` 写 `EXPREGS[0]` 并重算 CHR `:1013-1021`）·
IRQ 断言/撤销 `X6502_IRQBegin` / `X6502_IRQEnd(FCEU_IQEXT)`（`:269,227,833`）· 读 `g_cpu.scanline()` / `scanline_ref()`（`:255-256,278`）。

**裁决（r3 = a）与设计**（Q2-b 已否决，下列各项为必需项）：

1. 新增符号 `fceux11_mapper_event(ctx, kind, a, b, &plan)`；kind 枚举建议：`1 = HBlank`（a = scanline，b = scanline_ref）· `2 = PpuChrRead`（a = `A & 0x1FFF`）· `3 = Reset`（可选，或沿用既有 `fceux11_mapper_reset`）。
2. IRQ 不走回调，而走**新 op kind**：`IrqBegin` / `IrqEnd`（aux = `FCEU_IQEXT`）。Rust 只在 plan 里**请求** IRQ，由 C++ 执行器施加 —— 「Rust 决定、C++ 执行」不变式保持成立。
3. **hook 的安装与生命周期留在 C++**（`GameHBIRQHook` / `PPU_hook` 的赋值与 `on_close` 置空，沿用 `mmc3_base_cart.cpp:41-43` 与 `mmc3.cpp:1614` 的既有模式）。事件通道是**单向**的：C++ → Rust。
4. 三种 hook 变体（普通 / KickMaster / PALStarWars）的差异只是「额外的条件时钟」，应表达为 **board profile 的一个字段**（hook 变体 id），而不是三份 C++ 代码。
5. **性能面**：每扫描线一次 FFI 调用 + 一次 plan 应用（60 次/帧），写 handler 每次写也进 Rust。MMC3 是**第一个**把每扫描线回调搬进 Rust 的家族，必须量化（Q6）。
6. **legacy 路径不受影响**：28 个外部文件继续用 `MMC3_hb` 等 C++ hook；两条路径共用全局 `GameHBIRQHook` / `PPU_hook` 槽，交替装载时由 `on_close` 置空（R11）。
7. **IRQ 等价性的首要锚**：`blargg_manifest` 的 `mmc3_irq_1..6` **不在** known_fail（当前通过）⇒ 迁移后必须继续通过；12 条冻结失败逐字不变。

### 2.3 计划容量与 op 表治理

- **容量（r4 = a 已裁决）**：`MAX_PLAN_OPS` 16 → **32**（`Plan` = 4 + 32 × 12 = 388 字节，仍可栈上持有、无分配、无生命周期问题）。生成头常量、执行器 `static_assert`、Rust 布局锁三处同步。**否决 b（拆多段）**：会破坏「执行器遇错即停、绝不部分施加」的语义并引入多 plan 生命周期；**否决 c（组合原语）**：会把 bank → 页指针的掩码数学搬进 Rust，违反「掩码数学只有一份 C++ 实现」的不变式。**余量锁口径**（建议，待 P0 实测校准）：实测单 plan 最大 op 数 ≤ `MAX_PLAN_OPS − 4`（当前估算最坏 26 ≤ 28）。
- **新 op kind（只增不改号）**：

| 编号 | 名称 | 语义 | 服务于 |
|---|---|---|---|
| 16 | `SetChr1r` | `setchr1r(aux /*chip*/, a /*addr*/, b /*bank*/)` | 74 / 119 / 191 / 192 / 194 / 195 / 205 |
| 17 | `SetChr2` | `setchr2(a, b)` | 76 / 197 |
| 18 | `SetChr4r` | `setchr4r(aux, a, b)` | 165 |
| 19 | `SetPrg4r` | `setprg4r(aux, a, b)` | 195 / 198 |
| 20 | `IrqBegin` | `X6502_IRQBegin(aux)` | 全族 IRQ（**r3 = a 必需**） |
| 21 | `IrqEnd` | `X6502_IRQEnd(aux)` | 全族 IRQ（**r3 = a 必需**） |
| 22 | `SetupPrgMapping`（可选） | `SetupCartPRGMapping(aux, a /*size*/, b /*writable*/)` | WRAM chip 0x10 |
| 23 | `SetupChrMapping`（可选） | 装**新** CHR 缓冲（与现有 kind 15「复用现有缓冲」区分） | 74 / 119 / 165 / 191 / 192 / 194 / 195 / TQROM |

- **新 handler id**：`22 = ANull`（装空读 handler，mapper 49）。
- **治理锁**：op 编号「1..=N 连续无洞无重号」锁扩到新上限 · `MAX_PLAN_OPS` 余量复核锁 · 未知 kind / handler id 仍然**硬错并置共享失败标志**（绝不跳过）· 执行器 `static_assert` 与生成头一致性锁。
- ⚠️ **既有遗留（D2 附带裁决 = 继续拒绝并登记）**：kind 9 `SetMirrorW` 与 kind 10 `SetNtaMem` 在执行器里**当前被直接拒绝**（`mapper_rust_exec.cpp:155-164`）。MMC3 的 `setmirror(MI_0 + n)`（118 / TLSROM / TKSROM）**不需要**它们 —— 现有 `SetMirror` 的 op.a 原值直传 `setmirror`（`mapper_rust_exec.cpp:146-148`），而 `MI_0 = 2`（`cart.h:158`）。⇒ **保持拒绝 + 登记为「未实现能力」**；P0 复核 `MI_0` 取值与 `setmirror` 取值域（不猜）。

### 2.4 状态单元（多 cell 共享机制）

- **裁决（r4 = a）**：`MapperInit` 增 `cells` 指针 + `cell_count`，每格 `{ptr, len, tag}`；Rust 拥有堆单元并暴露**稳定地址**，C++ 用 `AddExState(ptr, len, 0, tag)` 注册 —— 沿用 `LATC` / `DIPSW` / `WRAM` 的既有模式，从「两格特例」升级为「N 格通用」。
- **上限**：`MAX_CELLS = 24`（建议值，待 P0 按 41 板实测标签数校准）+ 静态上限锁；tag 字符串**逐字复刻 legacy**（长度以 legacy 为准，P0 逐条核对，不假设 4 字符）。
- **地址稳定锁**：savestate loader 直接写指针 ⇒ 每格的地址在 ctx 生命周期内不得变化（独立堆单元，不随 Vec 扩容移动）。
- **新增一类 cell：进程级 cell**（Q5 = a 的落点）：`mmc3opts`（`uint8`，`mmc3.cpp:80`）与 `isRevB`（`static int`，`:101`）**都不在 `MMC3_StateRegs` 里** ⇒ 纯进程级遗留量，**只共享地址、不注册 ex-state**，长度按 legacy 类型（1 字节 / `int`），跨 ctx 存活、不随 `close` 释放。
- **存档标签与顺序必须逐字复刻**：`MMC3_StateRegs`（`REGS` 8 · `CMD` · `A000` · `A001` · `IRQR` · `IRQC` · `IRQL` · `IRQA`，`mmc3.cpp:88-98`）+ 各板 `EXPR`(1–5) / `KTEX` / `CMDI` / `PPUC` + `CHRR` / `WRAM`。
- **snapshot 形状按板**：mapper 4 = 17 字节寄存器体（`Mmc3Cart::save_mapper_state()`，`mmc3.cpp:1618-1637`），其余 = 16 字节 `MapperStrategyA` 默认体 —— 与既有 25 个金标的体长一致。
- **与既有两格的关系（r4 = a 已裁决）**：`latche` / `dipswitch` 作为 cells 的特例**保留**，三族 ABI 零改动。**否决 b（每族固定槽）**：等于每族加一批槽位，MMC5 / N106 还要再改 ABI；**否决 c（在 rev 5 收敛既有两格）**：要动三族 ABI 并额外证明零回归，收益仅少两个字段。

### 2.5 板级输入字段与掩码

- `MapperSpec` 增：`crc32` · `unif_chrram` · `split_prg_chip` / `split_chr_chip`（对应 `PRGsize[1]` / `CHRsize[1]`，mapper 205）· 显式 `prg_kb` / `chr_kb` / `wram_kb` / `battery`（对应 `GenMMC3_Init` 的五个参数）。
- `CRC32` 的两个用途必须进 Rust 才能决定分支：选 hook 变体（`mmc3.cpp:394-401`）与 mapper 4 的 `ws = 0`（Low-G-Man，`:444`）。备选方案：由 C++ 把分支折算成 board / option 位再传（避免把 ROM 指纹塞进 spec）。
- **掩码改写（D1 附带裁决 = b）**：`PRGmask8[0]` / `CHRmask1[0]` / `CHRmask2[0]`（`:369-371`）**留在 C++ Init**，不新增 `SetBankMask` op —— 与现有桥把 PRG mapping / 内存填充放在 C++ Init 的做法一致，避免 op 表膨胀。

### 2.6 分派加性化（宏观收益项）

- 现状：`create` 里 `board == 0` → NROM，否则先 `Latch::new` 再 `AddrLatch::new`（`ffi.rs:201-222`）；每加一族都要改 `enum Board` 与 create / power / write / reset / resync / snapshot 的**每一个分派臂**。
- 提案：改为**表驱动 / 注册式分派**（每族提供 `fn(spec) -> Result<BoardImpl, MapperError>`，六个入口的分派收敛到一处），使新族接入只需「新增一个模块 + 一行注册」。
- 验收：三族（NROM / datalatch / addrlatch）行为、指纹与门禁读数**逐字不变**。
- 意义：直接压低后续每一族的边际成本 —— 这正是框架化计划 §十一「边际成本闸门」要保的指标。

### 2.7 共享桥模板

- 把三个桥约 60% 的重复抽成 `src/mapper_rust_bridge.{h,cpp}`：live-context 持有 · `MapperSpec` 填充 · create 失败处理 + `test_inject_init_failure` · ex-state（cells）注册 · `Env` 构造 · Power / Reset / Close / StateRestore thunk · `save_mapper_state` 包装。
- 顺带消除 `mapper_addrlatch_rust.cpp:224-241` 与 `kReads` 表的重复开关。
- 验收：三族既有指纹与门禁读数逐字不变；MMC3 桥只写家族特有部分（多 handler 表、cells 列表、事件转发）。

### 2.8 锚治理（证据闸门）

框架化计划 §十一 的**证据闸门**：每个新家族必须有**至少一条与实现无关的独立锚**，只有自捕获指纹 = 不合格。MMC3 的独立锚：

1. **12 条冻结的 blargg MMC3 失败必须逐字不变**（错误码 + `eventually_pass` / `runppu` 标志），`blargg_manifest` 的 18 条 `category: mmc3` 状态不得变化；
2. **手抄自 legacy 源码的 op 级期望表**（`FixMMC3PRG` / `FixMMC3CHR` / `MMC3_CMDWrite` / `MMC3_IRQWrite` 的每个 case，仿 addrlatch §A.2 的「sync 原文逐条抄录」）；
3. 25 个既有 `golden_mapper/*.bin` **零漂移**；`mapper_byte_diff` 175 案零漂移；
4. `mapper_load_test` 的 A1 / A2 / A5 锁同步更新后全绿；4 条 kgmqa（035 / 036 / 069 / 075）状态不变。

**变异腿按能力设腿**（不按板）：op kind 16–23 · 容量上限 · 状态单元 · 事件通道 · IRQ 断言/撤销 · hook 变体选择 · 分派表 · 桥模板 · 存档标签顺序。每条必须能变红，且还原后全绿。

### 2.9 裁决项（Q1–Q7 **全部已裁决**：r2 = Q1 · r3 = Q2 · r4 = Q3–Q7 + 附带 D1 / D2）

| # | 事项 | 选项 | 裁决（r2–r4） |
|---|---|---|---|
| **Q1** | 迁移范围 | A 整族一次清零（约 75 Init / 29 文件）· B 两段式 · C 只迁 25 个有金标的号 | **已裁决（r2）= B** —— 41 板迁 Rust + 28 个外部文件保留 legacy 内核 + 外部板另立计划；代价是本计划删不掉共享内核（判据①偏离，见 §2.1） |
| **Q2** | 定时/事件归属 | a 新增事件通道 + IRQ op（Rust 持 IRQ 状态机，C++ 持 hook）· b IRQ 计数器留 C++，Rust 只管映射 | **已裁决（r3）= a** —— IRQ 状态机归 Rust；op kind 20 / 21 与 `fceux11_mapper_event` 升为必需；Q2-b 已否决（后续家族不再各自改框架） |
| **Q3** | 计划容量 | a `MAX_PLAN_OPS` 16 → 32 · b power 拆多段 · c 组合原语 op | **已裁决（r4）= a** —— power 实测 22–26 op；b 会破坏「遇错即停、绝不部分施加」并引入多 plan 生命周期；c 会把掩码数学搬进 Rust（违反不变式） |
| **Q4** | 状态共享机制 | a 通用 N 格 cells 表（`latche` / `dipswitch` 作为特例保留）· b 每族加固定槽 · c 在 rev 5 一并收敛既有两格 | **已裁决（r4）= a** —— 上限 24；b 等于每族加一批槽位（MMC5 / N106 还要再改 ABI）；c 要动三族 ABI 并额外证明零回归，收益仅少两个字段 |
| **Q5** | 跨载入泄漏（`mmc3opts` 只 OR / `isRevB` 不恢复） | a 逐字复刻（parity-first）· b 修正为每上下文独立 | **已裁决（r4）= a，实现形态 = 进程级共享 cell** —— parity-first 不可协商（唯一例外是「已证实会破坏运行的缺陷」，而这是 legacy 既有行为）。双路径下 Rust 侧必须是**进程级**单元且 legacy 侧访问**同一地址**，否则交替装载行为不一致；两者都不在 `MMC3_StateRegs` 里 ⇒ 不注册 ex-state。修正仍另立小项（§八 登记项 2） |
| **Q6** | 性能门禁 | a 新增硬门禁 · b 只做量化预算 + advisory 读数 | **已裁决（r4）= b** —— 现有 bench 只有 `bench_tolerance_test`（`LABELS perf` + CI `continue-on-error`），且本仓有 runner 性能差异导致 CI 事故的既往史；Q2 = a 后每扫描线 FFI 开销**尚无本机数据**。⇒ P1 末做 A/B 并入档，**不新增硬门禁**、不改 `-LE perf` 排除集；建议预算 ≤ +2%（建议值，待实测校准） |
| **Q7** | 版本与发版 | a 收口即发版 · b 不动版本号、发版由业主另行明示 | **已裁决（r4）= b** —— 沿用 mapper0 / datalatch / addrlatch 三份计划的口径；且本计划含双路径与判据①偏离，仓促发版会把过渡态暴露给用户。**提示**：若日后发版，建议 minor（2.2.0）而非 patch |

---

## 三、目标架构

### 3.1 不变式（沿用四条 + 新增两条）

1. **Rust 决定、C++ 执行**：Rust 不读总线、不回调 C++、不持函数指针、不进取指与读热路径；C++ 是唯一写 Bus 的地方。
2. **单一拓扑**：迁到 Rust 的板一律注册。
3. **未知即硬错**：未知 op kind / handler id 一律硬错并置共享失败标志，绝不跳过。
4. **parity-first**：legacy 怪癖逐字复刻，只登记不改。
5. **（新增）事件通道单向**：C++ → Rust；Rust 只能通过 plan op 请求 C++ 施加 IRQ，不得反向回调。
6. **（新增）已迁板路径上的 C++ 残留只准是引擎接线**：chip 分配与填充、hook 生命周期、`AddExState` 注册、读开放总线 —— **不得含映射决策**（由 G7 守卫钉住）。**legacy 内核为 28 个外部文件原样保留**，不在本不变式约束内（登记为过渡岛）。

### 3.2 Rust 侧模块结构（建议）

- `boards/mmc3/mod.rs` —— 家族状态机与 profile 表（板 = 常量行 + sync 函数，沿用 latch / addrlatch 的表驱动形态）。
- `boards/mmc3/irq.rs` —— IRQ 计数器 / latch / reload / revB 语义（`ClockMMC3Counter` 的纯状态机版）。
- `boards/mmc3/events.rs` —— 事件入口的 kind 分派（hb / ppu-chr-read）。
- `state_cells.rs` —— 通用 N 格状态单元（`latche` / `dipswitch` 作为特例）。
- `dispatch.rs` —— 表驱动分派（替代 `enum Board` 的逐臂 match）。
- `plan.rs` / `core/mod.rs` / `ffi.rs` —— op 表扩到 23、容量 32、spec 扩字段、新增 `fceux11_mapper_event`。

### 3.3 C++ 侧结构（建议）

- `src/mapper_mmc3_rust.{h,cpp}` —— 41 个已迁板的蹦床 + 注册 + 事件转发（**不含映射决策**）；外部 28 个文件继续用 `mmc3.cpp` 的 legacy 内核。
- `src/mapper_rust_bridge.{h,cpp}` —— 共享桥模板（三族 + MMC3 共用）。
- `src/mapper_rust_exec.{h,cpp}` —— 执行器扩 op kind 16–23 / handler id 22 / 事件入口；未知仍硬错。
- `src/boards/mmc3.cpp` —— 迁完后 = 41 个蹦床 / 注册 + **原样保留的 legacy 内核**（仅供 28 个外部文件）；`mmc3.h` / `mapinc_mmc3.h` 的导出符号**不动**（外部板依赖）。

### 3.4 ABI rev 5 形状（**建议，待 P0/P1 定稿**）

| 面 | 现状（rev 4） | rev 5 建议 |
|---|---|---|
| `MapperSpec` | 32 字节，11 字段 | 增 `crc32` · `unif_chrram` · `split_prg_chip` / `split_chr_chip` · 显式 `prg_kb` / `chr_kb` / `wram_kb` / `battery` |
| `MapperInit` | 48 字节（ctx / wram / wram_len / latche_len / latche_ptr / dipswitch_ptr / bus_conflict / wram_enabled / battery / mapper_number） | 增 `cells` 指针 + `cell_count`（`latche_ptr` / `dipswitch_ptr` 保留为特例） |
| 符号 | 9 个（probe / create / begin / power / write / resync / reset / snapshot / close） | 增 `fceux11_mapper_event`（**r3 = a 必需**） |
| op kind | 1–15（9 与 10 被执行器拒绝） | 16–23（见 §2.3），并裁决 9 / 10 的去留 |
| handler id | 0 / 1 / 16–21 | 增 22（`ANull`） |
| `MAX_PLAN_OPS` | 16 | 32 |
| 分派 | `enum Board` + 逐臂 match | 表驱动 / 注册式 |

**与已迁三族的关系**：NROM / datalatch / addrlatch 的**行为、指纹、门禁读数必须逐字不变**；rev 5 只做加性扩展（cells 特例保留、分派表等价重构）。

---

## 四、阶段编排

### P0 · 清点与基线（不写业务）

1. 逐条复核 §一 的全部读数（含 41 vs 42 的 Init 计数差、`add_test` 68/67 在条件块下的实际生成数、断言数的自证 vs 推导口径）。
2. **冻结基线**：构建 EXIT=0 · `ctest -LE perf` · CI 同款两条 cargo · `mapper_byte_diff` 175 案 · 12 条 blargg MMC3 冻结失败 · 4 条 kgmqa · **25 个 MMC3 金标的 SHA256** · `bench_full_frame` 读数。
3. 订正 §1.9 的 8 条文档偏差（**只改文档，不改代码**）。
4. 产出 **41 Init 逐板维度表**：Init / wrap（pwrap·cwrap·mwrap）/ 写窗口 / 读 handler / reset / wram / chr-ram / IRQ 变体（`isRevB`）/ hook 变体 / 状态标签 / 注册状态 / 金标 / byte-diff 用例。
5. 产出 **op 需求表** 与 **手抄 op 级期望表**（证据闸门；仿 addrlatch §A.2 的「sync 原文逐条抄录」，逐位对照 legacy 源码，不凭直觉）。
6. **Q1–Q7 业主裁决**。

**出口**：`git diff` 只含 `docs/plans/`；未写任何实现代码；基线读数入档。

### P1 · 框架扩容（前置，不迁板）—— ABI rev 4 → 5

| 子阶段 | 内容 | 必配锁项 |
|---|---|---|
| **P1-a** | `MAX_PLAN_OPS` 16 → 32 · op kind 16–21（4 个映射 + IRQ 2 个）· handler id 22（`ANull`）· 裁决 kind 9 / 10 去留 | op 编号 1..=N 连续无洞无重号 · 容量余量复核 · 未知 kind/id 硬错 · 生成头一致性 · 执行器 `static_assert` |
| **P1-b** | 状态单元（**r4 = a**）：`MapperInit` 增 cells 表（上限 24）· **进程级 cell**（`mmc3opts` · `isRevB`，跨 ctx 存活、不随 close 释放、不注册 ex-state）· 存档标签注册 helper · `latche` / `dipswitch` 作为特例保留 | cells 布局锁 · 标签顺序锁 · 地址稳定锁 · 进程级 cell 生命周期锁 · 三族零回归锁 |
| **P1-c** | `MapperSpec` 扩字段（`crc32` · `unif_chrram` · split chip · 显式 prg·chr·wram·battery）· 掩码改写按 §2.5 裁决落地 | spec 布局锁（size / align / offset） |
| **P1-d** | **事件通道（r3 = a：必需项）**：`fceux11_mapper_event` + `IrqBegin` / `IrqEnd` op + C++ hook 持有者 + hook 变体 id | 事件入口锁（**无板可用时直接驱动执行器**，仿 `mapper_op_setchr8r_test` / `mapper_reset_phase_test` 的做法）· 单向性锁（Rust 侧无函数指针 / 回调） |
| **P1-e** | 分派加性化（表驱动）+ 共享桥模板 `mapper_rust_bridge.{h,cpp}` | 三族指纹与门禁读数**逐字不变** · 消除 addrlatch 重复开关表 |

**出口**：三族（NROM / datalatch / addrlatch）行为、指纹、门禁读数逐字不变；变异腿按能力闭合；**性能 A/B 读数入档（r4 = b：不新增硬门禁）**。

### P2 · 试点（3 板）

- **mapper 4**：17 字节状态体 · 25 个金标之首 · 12 条冻结 blargg 失败直接相关 · `CRC32` 选 hook 变体 · Low-G-Man 的 `ws = 0` 分支。
- **mapper 165**：`PPU_hook` 重度用户（`M165PPU` / `M165CWM`），验证事件通道。
- **一个未注册号**（134 或 196）：验证单一拓扑 + A1 名单同步 + 16 字节默认状态体。

**出口**：三板指纹全绿 · 12 条 blargg 冻结失败逐字不变 · 25 个金标零漂移 · `mapper_load_test` A1/A2/A5 绿。

### P3 · 族内扩面（`mmc3.cpp` 剩余 38 个 Init）

分三批，每批配指纹用例与变异腿：

1. **已注册且有金标**：12 / 37 / 44 / 45 / 47 / 49 / 52 / 74 / 76 / 114 / 115 / 118 / 119 / 192 / 194 / 195 / 198 / 205 / 245 / 249 / 250 / 254 / 406；
2. **未注册**：134 / 196 / 197 + `GN45`（361 / 366）—— 同步把本族号移出 `kUnregisteredBoardPowerMappers`（48 → 相应收窄）；
3. **UNIF-only 11 个 Init**：`UNLMaliSB` / `TBROM` / `TEROM` / `TFROM` / `TGROM` / `TKROM` / `TLROM` / `TSROM` / `TLSROM` / `TQROM` / `HKROM` —— 经 `UnifMapperEntryRegister` 注册（sentinel 编号，按号寻址仍不可达）。

**出口**：41 个 Init 全部单一拓扑；**已迁路径**内不再有映射决策（legacy 内核仅服务 28 个外部文件，见 P4）。

### P4 · 双路径并存与外部耦合面（r2 = B）

- **保留 legacy 内核**：`GenMMC3_Init` / `GenMMC3Power` / `MMC3RegReset` / `FixMMC3PRG` / `FixMMC3CHR` / `MMC3_CMDWrite` / `MMC3_IRQWrite` 与共享静态量、`pwrap` / `cwrap` / `mwrap` 原样保留；`mmc3.h` / `mapinc_mmc3.h` 导出不动。
- **切分已迁路径**：41 个已迁 Init 改走 `mapper_mmc3_rust` 蹦床；它们在 `mmc3.cpp` 里的 wrap 函数与板级逻辑迁入 Rust profile / sync 后**删除**。
- **双路径互不污染**：同进程交替装载（已迁板 ↔ 外部板）用例；`mmc3opts` / `isRevB` 这类跨载入静态量在两条路径上的行为差异**显式登记**（与 Q5 一并裁决）。
- **外部板迁移计划立项**：为 26 个板文件（34 个 Init）另立计划，作为判据①的补偿承诺；本计划只登记范围与顺序，不动手。

**出口**：28 个外部文件编译通过且行为逐字节不变（175 案 byte-diff 零漂移 + 交替装载用例全绿）；legacy 调用方计数 == 28（G7）。

### P5 · 删除已迁路径的 legacy + 守卫 + 变异腿

- 删除范围**仅限 41 个已迁板**在 `mmc3.cpp` 里的 wrap 函数、板级 Power / Reset 与映射决策代码；**共享内核与静态量保留**（外部板仍在用）。
- G 系列守卫入 Rust 锁测试（读 C++ 源码树，仿既有 G1 / G2 / G7 / G10 的做法 —— **守卫没人跑就等于没有**）。
- L 系列变异腿全闭合（按能力设腿，见 §2.8）。

**出口**：「必须为空的检查」全过 —— 判据在 P0 写死：① 41 个已迁 Init 对 `GenMMC3_Init` / `pwrap` / `cwrap` / `mwrap` / `FixMMC3*` 的调用数为 0；② legacy 调用方计数 == 28；③ 已迁路径内 `setprg*` / `setchr*` / `setmirror` 调用数为 0。

### P6 · 收口

- CHANGELOG · `AGENTS.md` 治理表加一行 · 站点 12 语言页 · 计划移入 `docs/history/plans/`（内容冻结）。
- **版本号（r4 = b 已裁决）**：本计划**不动版本号**、不 push / 不 tag / 不发版，发版由业主另行明示（沿用 mapper0 / datalatch / addrlatch 三份计划的口径）。**提示**：若日后发版，建议按 **minor（2.2.0）** 而非 patch —— 框架扩容（ABI rev 4 → 5 + 事件通道 + 双路径）是结构性变更，patch 会让 CHANGELOG 读者低估影响面。

---

## 五、门禁与验收总表

| 门禁 | 判据 | 基线（**待 P0 冻结**） | 本计划目标 |
|---|---|---|---|
| 构建 | EXIT=0（含许可证头 `check.py`） | v2.1.3 收口读数 | 全程 EXIT=0 |
| `ctest -LE perf` | 不回归 | 67（文本统计） | P1 每步新增锁项；收口读数入档 |
| `cargo test -p fceux11-mapper` | 0 failed | 131 | 收口读数入档 |
| 三族指纹 | **逐字不变** | mapper0 8 用例 / 64 断言 · latch 40 / 615 · addrlatch 5 板 + 18 板 / 162 步 | 零改动 |
| MMC3 新指纹 | 新增 | 无 | P2 三板 + P3 全族（用例数 / 断言数入档） |
| `mapper_byte_diff` | 零漂移 | 175 案 169 pass / 6 skip / 0 fail | 零漂移 |
| MMC3 金标 | SHA256 零漂移 | 25 个（`mmc3.bin` 17B 体 + 24 个 16B 体） | 零漂移 |
| blargg MMC3 | **逐字不变** | 12 条冻结失败 + 18 条 manifest | 错误码与标志全部不变 |
| **IRQ 等价性**（r3 新增） | `mmc3_irq_1..6` 继续通过 | 6 条**不在** known_fail（当前通过） | 迁移后仍全部通过；12 条冻结失败逐字不变 |
| F11QA | 状态不变 | `kgmqa-035` / `036` / `069` / `075` | 不新增 `pass_to_fail` |
| `mapper_load_test` | 全绿 | 主表 10 例 + A1 / A2 / A5 | 名单同步后全绿 |
| `unif_load_test` | 全绿 | 31 处 `check(` | 新增 UNIF-only MMC3 板用例 |
| 性能（**r4 = b：只量化，不新增硬门禁**） | A/B 差值入档 | `bench_full_frame` 68.685 ms（`baseline_v1.10.json`，ROM = `fixtures/mapper_mmc3.nes`） | P1 末做 legacy vs Rust 的 A/B（三项 bench）；**建议预算 ≤ +2%（建议值，待实测校准）**；超预算触发 R2；不改 `-LE perf` 排除集 |
| **双路径一致性**（r2 新增） | 已迁板与 legacy 路径互不污染 | 无 | 同进程交替装载（已迁板 ↔ 外部板）用例全绿；`mmc3opts` / `isRevB` 的路径差异显式登记 |

---

## 六、反向守卫（与代码同提交）

| 编号 | 守卫 | 判据 |
|---|---|---|
| **G1** | 单一执行器 | 只有 `src/mapper_rust_exec.cpp` **定义** `apply_op` / `apply_plan` |
| **G2** | 唯一 ABI 调用点 | 只有桥（`mapper*_rust.cpp`）调用 `fceux11_mapper_*` |
| **G3** | 无 legacy 岛 | 已迁板不得保留 C++ sync / Cart 子类 / power 例程（判据是**定义**而非提及，注释里出现名字不算） |
| **G4** | 生成头一致 | 生成头常量与 Rust 常量逐条一致（头锁） |
| **G5** | op 表治理 | 编号 1..=N 连续无洞无重号 · `MAX_PLAN_OPS` 余量复核 |
| **G6** | 未知即硬错 | 未知 op kind / handler id 必须硬错并置共享失败标志 |
| **G7** | **双路径边界**（r2 = B） | ① 41 个已迁 Init 对 `GenMMC3_Init` / `pwrap` / `cwrap` / `mwrap` / `FixMMC3PRG` / `FixMMC3CHR` / `MMC3_CMDWrite` / `MMC3_IRQWrite` 的调用数为 0；② legacy 内核的调用方计数**恰好 28** 个外部文件；③ 已迁路径内 `setprg*` / `setchr*` / `setmirror` 调用数为 0 |
| **G8** | 存档契约 | 标签集合、顺序与体长逐字复刻（`REGS` / `CMD` / `A000` / `A001` / `IRQR` / `IRQC` / `IRQL` / `IRQA` / `EXPR` / `KTEX` / `CMDI` / `PPUC` / `CHRR` / `WRAM`） |
| **G9** | 单一拓扑 | 41 个 Init 全部注册；`kUnregisteredBoardPowerMappers` 不再含本族号；UNIF-only 经 `UnifMapperEntryRegister` 且 `find_mapper(sentinel)` 仍为 null |
| **G10** | 事件通道单向 | Rust 侧不出现函数指针 / 回调；C++ 侧 hook 生命周期仍由 `on_close` 置空 |
| **G11** | 三族零回归 | NROM / datalatch / addrlatch 的指纹与门禁读数逐字不变 |
| **G12** | **跨载入泄漏钉死（r4 = a）** | ① 进程级 cell（`mmc3opts` 1B · `isRevB` `int`）地址稳定、跨 ctx 存活、不随 close 释放、**不注册 ex-state**；② legacy 路径的同名静态量改为访问**同一地址**；③ 同进程二次装载用例与 legacy 一致，且**用例顺序固定**（顺序敏感，见 R13） |

---

## 七、风险与 kill criterion

| 编号 | 风险 | 缓解 | 触发即停的判据 |
|---|---|---|---|
| **R1** | 事件通道设计返工（按现有 `Plan` 硬塞） | P1-d 先做**无板可用的锁项**，把语义钉死再迁板 | P1-d 的锁项无法在不依赖具体板的情况下驱动 ⇒ 停并重设计 |
| **R2** | 性能回归（每扫描线 + 每次写都进 Rust；**r3 = a 后不可回避**） | P1 末做 A/B 量化；必要时优化事件入口（压低每扫描线的 plan 开销）；**不得自行退回 Q2-b** | A/B 差值超出 Q6 预算 ⇒ 停并**请业主重新裁决 Q2** |
| **R3** | parity 破坏 | 25 金标 + 175 案 + 12 条冻结 blargg + 手抄 op 期望表 | 任一项漂移即停 |
| **R4** | 跨载入泄漏（`mmc3opts` / `isRevB`） | **r4 = a：进程级共享 cell 复刻**（Rust 拥有、legacy 侧访问同一地址）+ 二次装载用例 | 二次装载用例红，或两条路径的遗留状态不同步 ⇒ 停 |
| **R5** | 外部耦合断链（28 个文件） | P4 外壳 + G7 守卫；外部迁移另立计划 | 任一外部板行为变化即停 |
| **R6** | op 表膨胀失控（15 → 23） | 每个新 kind 必须有板使用 + 锁项；编号只增不改 | 出现无板使用的 kind ⇒ 停并回收 |
| **R7** | 状态单元机制不足 | P1-b 先用 MMC3 的 15+ 块标签做可行性验证 | cells 表无法表达某板的标签顺序 ⇒ 停并回到 Q4-b |
| **R8** | 误删仍有使用者的 legacy 部件 | P5 必须在本计划范围内**全迁后才删** | 任一非本族板行为变化 ⇒ 停 |
| **R9** | 工具链 / 构建环境（VS 2026 · PCH 缓存生成头 · cbindgen） | 沿用 addrlatch §11.1 台账；ABI 变更后**第一件事确认 PCH 重建** | 构建与源码不一致 ⇒ 停 |
| **R10** | 边际成本失控 | P1 一次性摊薄；P2/P3 统计单板成本 | 单板边际成本高于已迁家族均值 ⇒ 停并把结论写成「仅高耦合家族值得迁」 |
| **R11** | **双路径状态分裂**（r2 新增）：legacy 静态量与 Rust ctx 两套状态并存。**r4 更正**：`mmc3opts`（`uint8`，`:80`）与 `isRevB`（`static int`，`:101`）**都不在 `MMC3_StateRegs` 里** ⇒ 纯进程级遗留量；`kt_extra` **已注册为 `KTEX` ex-state**（`:387`）会进存档，不属此类 | 交替装载用例 + 差异显式登记；**r4 = a 后两条路径共享同一进程级 cell** | 交替装载用例红，或两条路径的遗留状态不同步 ⇒ 停 |
| **R12** | **判据①偏离**（r2 新增）：本计划删不掉共享内核，「整族清零」推迟 | 外部板迁移计划立项作为补偿承诺（§八 登记项 5）；本计划出口判据改为「已迁路径无映射决策 + legacy 调用方 == 28」 | 外部板迁移计划未立项即收口 ⇒ 停 |
| **R13** | **进程内历史依赖 / 测试顺序敏感**（r4 新增）：进程级 cell 让行为依赖装载历史，同一进程内用例顺序不同读数会不同 | 门禁显式覆盖二次装载并**固定用例顺序**；指纹只记与进程状态无关的量（沿用 addrlatch §11.4 教训 2） | 出现无法复现的读数漂移 ⇒ 停并回到 Q5 重新裁决 |

---

## 八、登记项（本计划不做，但不许忘）

1. **12 条 blargg MMC3 失败的根因**（精度专项，另立）—— 本计划只保证逐字不变，不修。
2. `mmc3opts` / `isRevB` 跨载入泄漏的**修正**（**r4 = a 复刻后仍另立小项**；本计划只复刻，不修）。
3. **sachen 家族**（15 iNES + 15 UNIF，无定时需求）—— 框架扩容完成后的低风险批次候选。
4. 后续家族顺序：MMC1（timestamp + IRQ hook）→ MMC2&4（PPU hook）→ bandai（IRQ）→ VRC*（IRQ + 音频）→ MMC5（IRQ + PPU + 音频）。
5. **外部 26 个 MMC3 派生板文件（34 个 Init）的迁移计划 —— 判据①的补偿承诺**（r2 已定）：本计划收口前必须立项，否则「整族清零」永远不成立。
6. 性能硬门禁（**r4 = b：本计划不新增**；待 P1 的 A/B 数据再由业主决定是否升级）。
7. `mapinc_mmc3.h:20` 的「68 MMC3-derived mappers」口径查证。
8. `116.cpp` 自带 MMC3 实现与 `mmc3.cpp` 注册条目的耦合处置。
9. **扩展音频通道**（N106 / VRC6 / VRC7 / MMC5）—— 本框架尚无 plan 语义。
10. op kind 9 `SetMirrorW` / kind 10 `SetNtaMem` 的去留（当前被执行器拒绝）。
11. **双路径期间的行为差异台账**（r2 新增，r4 更正）：`mmc3opts`（`uint8`）与 `isRevB`（`static int`）是**纯进程级遗留量**（都不在 `MMC3_StateRegs`）；`kt_extra` 已注册为 `KTEX` ex-state 会进存档，不属此类。台账逐条登记，不悄悄修。

---

## 九、变更记录

| 轮次 | 日期 | 内容 |
|---|---|---|
| **r1** | 2026-12-17 | **立项**。选型 = **MMC3 家族** + **框架扩容（ABI rev 4 → 5）作为 P1 前置**。事实底座来自 2026-12-17 三路只读取证 + 本机读码（**未构建、未运行**）：家族规模（`mmc3.cpp` 1866 行 / 41 个 Init / 31 个 iNES 号 / 16 个 UNIF 板名 / 全族约 75 个 Init）、注册状态（已注册 34 / 未注册 13）、耦合面（28 个外部 `.cpp` 依赖、27 个调 `GenMMC3_Init`、约 40 个引用内部符号、`116.cpp` 例外）、导出面、框架差距 13 条（7 条必须）、op 容量（power 22–26 > 16）、三个桥 60% 重复、锚资产（25 金标 / 40 条 byte-diff / 12 条冻结 blargg / 4 条 kgmqa / `mapper_load_test` A1·A2·A5 / 既有探针与调查文档）、门禁基线（**待 P0 复核**）、8 条文档偏差、备选家族对比。落 §二 架构裁决 9 节、§三 目标架构、§四 阶段 P0–P6、§五 门禁总表、§六 守卫 G1–G12、§七 风险 R1–R10、§八 登记项 10 条、§2.9 裁决项 Q1–Q7。**未写任何实现代码；版本号未动；未 push / 未 tag / 未发版。** |
| **r2** | 2026-12-17 | **业主裁决 Q1 = B（两段式）**。据此改写：① §2.1 —— **更正 r1 的「薄外壳」表述**（技术上不成立：外部板的 `pwrap` / `cwrap` / `mwrap` 本身就是 C++ 映射决策，部分还读总线 / 写 WRAM），改为**双路径并存**（41 已迁板走 Rust + 28 个外部文件保留 legacy 内核）；② 登记**判据①偏离**（本计划删不掉共享内核，补偿承诺 = 外部板迁移计划）；③ §四 P4 / P5 改为「保留 legacy 内核 + 只删已迁路径」，并写死三条「必须为空」判据；④ §六 G7 改为双路径边界守卫（已迁 Init 零调用 + legacy 调用方计数 == 28 + 已迁路径零 `setprg*` / `setchr*` / `setmirror`）；⑤ §三 不变式 6 与 C++ 结构改为「已迁路径」口径；⑥ 新增风险 R11（双路径状态分裂）与 R12（判据①偏离）、门禁行「双路径一致性」、登记项 5 强化与 11（差异台账）。**Q2–Q7 仍待裁决**（推荐值见 §2.9）；**未写任何实现代码；版本号未动；未 push / 未 tag / 未发版。** |
| **r3** | 2026-12-17 | **业主裁决 Q2 = a（事件通道进 Rust）**。据此改写：① §2.2 由「提案」升为**裁决与设计**，新增「legacy 路径不受影响（28 个外部文件继续用 C++ hook，共用全局 hook 槽由 `on_close` 置空）」与「IRQ 等价性首要锚（`mmc3_irq_1..6` 当前通过、迁移后必须继续通过）」；② op kind 20 / 21 与 `fceux11_mapper_event` 由可选升为**必需**（§2.3 / §3.4 / §四 P1-d）；③ §A.3 第 7 / 8 条档位由「若迁」改为**必须**，并标注 Q2-b 已否决；④ §七 R2 缓解改为「不得自行退回 Q2-b，超预算即停并请业主重新裁决」；⑤ §五 新增门禁行「IRQ 等价性」；⑥ §〇 G2 与 §1.4 第 5 条标注 r3 已定。**Q3–Q7 仍待裁决**（推荐值见 §2.9）；**未写任何实现代码；版本号未动；未 push / 未 tag / 未发版。** |
| **r4** | 2026-12-17 | **业主授权逐项裁决 Q3–Q7（含附带 D1 / D2），全部按推荐项通过**：**Q3 = a**（`MAX_PLAN_OPS` 16 → 32；否决 b 拆多段 / c 组合原语）· **Q4 = a**（通用 N 格 cells，上限 24，`latche` / `dipswitch` 特例保留；否决 b 固定槽 / c 收敛既有两格）· **Q5 = a**（逐字复刻，**实现形态 = 进程级共享 cell**：`mmc3opts` / `isRevB` 由 Rust 拥有且 legacy 侧访问同一地址，否则双路径行为不一致；两者都不在 `MMC3_StateRegs` 里 ⇒ 不注册 ex-state）· **Q6 = b**（只做 A/B 量化 + advisory，建议预算 ≤ +2% 待实测校准，**不新增硬门禁**）· **Q7 = b**（不动版本号、不 push / 不 tag / 不发版；提示：若日后发版建议 minor 2.2.0）· **D1 = b**（掩码改写留 C++ Init，不新增 `SetBankMask`）· **D2 = 继续拒绝并登记**（kind 9 / 10 不需要：现有 `SetMirror` 的 op.a 原值直传足以表达 `setmirror(MI_0 + n)`）。连带改写：§2.3 容量与遗留项、§2.4 状态单元（含进程级 cell）、§2.5 掩码、§2.9 全表、§四 P1-b / P1 出口 / P6、§五 性能行、§六 G12、§七 R4 + **R11 更正**（`kt_extra` 属 ex-state 而非进程级）+ 新增 **R13**（进程内历史依赖 / 测试顺序敏感）、§八 登记项 2 / 6 / 11。**至此 Q1–Q7 全部已裁决**；**未写任何实现代码；版本号未动；未 push / 未 tag / 未发版。** |

---

## 十、附录 A · 立项取证结果（2026-12-17 读码；未构建、未运行）

### A.1 板清单（`src/boards/mmc3.cpp` 的 41 个 `*_Init`，不含 `GenMMC3_Init`）

| Init 符号（`mmc3.cpp` 行） | iNES 号（`ines_bmap.h` 行） | UNIF 板名（`unif_bmap.h` 行） |
|---|---|---|
| `Mapper4_Init` :441 | 4 (:50) | — |
| `Mapper12_Init` :482 | 12 (:58) | — |
| `Mapper37_Init` :527 | 37 (:83) | — |
| `Mapper44_Init` :568 | 44 (:90) | — |
| `Mapper45_Init` :642 | 45 (:91) | SuperHIK8in1 (:134) |
| `Mapper47_Init` :679 | 47 (:93) | — |
| `Mapper49_Init` :725 | 49 (:95) | — |
| `Mapper52_Init` :770 | 52 (:98) | — |
| `Mapper74_Init` :800 | 74 (:120) | — |
| `Mapper76_Init` :786 | 76 (:122) | — |
| `Mapper114_Init` :856 | 114 (:160) | — |
| `Mapper115_Init` :904 | 115 (:161) | — |
| `Mapper119_Init` :937 | 119 (:165) | — |
| `Mapper134_Init` :974 | 134 (:180) | — |
| `Mapper165_Init` :1028 | 165 (:211) | — |
| `Mapper191_Init` :1047 | 191 (:237) | — |
| `Mapper192_Init` :1068 | 192 (:238) | — |
| `Mapper194_Init` :1087 | 194 (:240) | — |
| `Mapper195_Init` :1122 | 195 (:241) | — |
| `Mapper196_Init` :1169 | 196 (:242) | — |
| `Mapper197_Init` :1221 | 197 (:243) | — |
| `Mapper198_Init` :1235 | 198 (:244) | — |
| `Mapper205_Init` :1287 | 205 (:251) | JC-016-2 (:179) |
| `Mapper245_Init` :1364 | 245 (:291) | — |
| `Mapper249_Init` :1404 | 249 (:295) | — |
| `Mapper250_Init` :1428 | 250 (:296) | — |
| `Mapper254_Init` :1456 | 254 (:300) | — |
| `GN45_Init` :1337 | 361 (:319) · 366 (:320) | — |
| `TKSROM_Init` :1500 | 118 TSKROM (:164) | TKSROM (:147) |
| `Mapper406_Init` :1545 | 406 (:324) | — |
| `UNLMaliSB_Init` :1203 | — | MALISB (:86) |
| `TBROM_Init` :1464 | — | TBROM (:139) |
| `TEROM_Init` :1468 | — | TEROM (:142) |
| `TFROM_Init` :1472 | — | TFROM (:144) · TR1ROM (:151) |
| `TGROM_Init` :1476 | — | TGROM (:145) |
| `TKROM_Init` :1480 | — | TKROM (:146) |
| `TLROM_Init` :1484 | — | TLROM (:148) · TVROM (:153) |
| `TSROM_Init` :1488 | — | TSROM (:152) |
| `TLSROM_Init` :1492 | — | TLSROM (:149) |
| `TQROM_Init` :1508 | — | TQROM (:150) |
| `HKROM_Init` :1518 | — | HKROM (:69) |

计数：41 个 Init；覆盖 **31 个 iNES 号**（`GN45_Init` 占两号）+ **16 个 UNIF 板名**；**UNIF-only = 11 个 Init / 13 个板名**。
⚠️ 另一路统计为 42 个 Init，**差 1 待 P0 复核**；`mapinc_mmc3.h:20` 声称的「68」与实测 27 个 include 文件、约 75 个全族 Init **均无法对账**。

### A.2 耦合分组表（`mmc3.cpp` 之外的 28 个 `.cpp`）

| 文件 | 寄存器 / 状态 | 替换 wrap | 核心调用 | 注册 / 备注 |
|---|---|---|---|---|
| `121.cpp` | EXPREGS · MMC3_cmd | pwrap · cwrap | Init · Power · FixPRG · FixCHR · CMDWrite | 已注册（自身） |
| `158B.cpp` | EXPREGS · MMC3_cmd | pwrap | Init · Power · FixPRG | 未注册（258） |
| `189.cpp` | EXPREGS · MMC3_cmd | pwrap | Init · Power · FixPRG | 已注册（自身） |
| `187.cpp` | EXPREGS · MMC3_cmd | pwrap · cwrap | Init · Power · FixPRG · CMDWrite | 已注册（自身） |
| `199.cpp` | EXPREGS · DRegBuf · MMC3_cmd | pwrap · cwrap · mwrap | Init · Power · FixPRG/CHR · CMDWrite · IRQWrite | 注册在 `mmc3.cpp` |
| `208.cpp` | EXPREGS · MMC3_cmd | pwrap | Init · Power · FixPRG | 未注册 |
| `411120-c.cpp` | EXPREGS · MMC3_cmd | pwrap · cwrap | Init · Power · FixPRG/CHR · RegReset | 未注册（UNIF） |
| `603-5052.cpp` | EXPREGS | — | Init · Power | 未注册（238） |
| `8237.cpp` | EXPREGS · MMC3_cmd | pwrap · cwrap | Init×2 · Power · FixPRG/CHR · CMD/IRQWrite | 未注册（215） |
| `830118C.cpp` | EXPREGS · MMC3_cmd | pwrap · cwrap | Init · Power · FixPRG/CHR · RegReset | 未注册 |
| `8in1.cpp` | EXPREGS · MMC3_cmd | pwrap · cwrap | Init · Power · FixPRG/CHR · CMD/IRQWrite | 未注册 |
| `a9746.cpp` | EXPREGS | — | Init · Power | 未注册（219） |
| `BMW8544.cpp` | EXPREGS · MMC3_cmd | pwrap · cwrap | Init · Power · FixPRG/CHR | 未注册 |
| `bs4xxxr.cpp` | EXPREGS · MMC3_cmd | pwrap · cwrap | Init · Power · FixPRG/CHR · CMDWrite | 未注册 |
| `coolboy.cpp` | EXPREGS · MMC3_cmd · DRegBuf · A001B | pwrap · cwrap | Init×3 · Power · FixPRG/CHR · CMD/IRQWrite · RegReset | 未注册（268） |
| `F-15.cpp` | EXPREGS · MMC3_cmd · A001B | pwrap | Init · Power · FixPRG | 未注册（259） |
| `et-100.cpp` | EXPREGS · MMC3_cmd · A001B | pwrap · cwrap | Init · Power · FixPRG/CHR · RegReset | 未注册 |
| `fk23c.cpp` | EXPREGS · MMC3_cmd · DRegBuf · A001B | pwrap · cwrap | Init×2 · Power×2 · FixPRG/CHR · CMD/IRQWrite · RegReset | 已注册（自身 · 176） |
| `et-4320.cpp` | EXPREGS · MMC3_cmd · A001B | pwrap · cwrap | Init · Power · FixPRG/CHR · RegReset | 未注册 |
| `h2288.cpp` | EXPREGS · MMC3_cmd · **m114_perm** | pwrap | Init · Power · FixPRG · CMDWrite | 已注册（自身 · 123） |
| `hp10xx_hp20xx.cpp` | EXPREGS · MMC3_cmd · A000B · A001B | pwrap · cwrap · mwrap | Init · Power · FixPRG/CHR · CMD/IRQWrite · RegReset | 未注册（260） |
| `kof97.cpp` | — | — | Init · Power · CMDWrite · IRQWrite | 未注册 |
| `sa-9602b.cpp` | EXPREGS · MMC3_cmd · **mmc3opts** | pwrap | Init · Power · FixPRG · CMDWrite | 未注册 |
| `sheroes.cpp` | EXPREGS · MMC3_cmd | cwrap | Init · Power · FixCHR · RegReset | 未注册 |
| `sl1632.cpp` | DRegBuf · MMC3_cmd | cwrap | Init · Power · FixPRG/CHR · CMD/IRQWrite | 已注册（自身 · 14） |
| `super24.cpp` | EXPREGS · MMC3_cmd | pwrap · cwrap | Init · Power · FixPRG/CHR · RegReset | 未注册 |
| `t-227-1.cpp` | EXPREGS · MMC3_cmd | pwrap · cwrap | Init · Power · FixPRG/CHR · RegReset | 未注册 |
| `mmc3_base_cart.cpp` | — | — | `GenMMC3Power`(:41) · `MMC3RegReset`(:46) | `Mmc3BaseCart` 与 24–26 个变体共享 |

**分组**：① 只读写寄存器、不换 wrap（603-5052 / a9746 / kof97）· ② 换 1 个 wrap（158B / 189 / 208 / F-15 / h2288 / sa-9602b / sheroes / sl1632）· ③ 换 2–3 个 wrap（其余 16 个）· ④ 只调 `GenMMC3Power` / `MMC3RegReset`（`mmc3_base_cart.cpp`）。
**只把 MMC3 当共享机制用**：除 `mmc3.cpp` 自身外，**28 个 `.cpp` 全部依赖其导出** ⇒ 删 `mmc3.cpp` 后全部断链。

### A.3 框架差距全表（13 条，含档位）

| # | MMC3 需求（证据） | 现有能力 | 缺口 | 候选加性扩展 | 档位 |
|---|---|---|---|---|---|
| 1 | `setchr1r`（:795,1044,1063,1082,1100,1259）· `setchr2`（:783,1216,1218）· `setchr4r`（:987）· `setprg4r`（:1117） | op 表无这 4 种 | 4 个映射 op 缺失 | kind 16–19 | **必须** |
| 2 | `setmirror(MI_0 + TKSMIR[A])`（:921,928；`MI_0 = 2`，`cart.h:158`） | `SetMirror` 的 op.a 原值直传 `setmirror` | 无 | 直接用（Rust 侧定义常量） | 可用现有机制 |
| 3 | power 计划 22–26 op（最坏 195 / 198 ≈ 26） | `MAX_PLAN_OPS = 16`，`Plan` 字面量 16 + `static_assert` | 全部 MMC3 板 power 超界 | 抬到 32（ABI 递增）· 或拆入口 · 或组合原语 | **必须** |
| 4 | `SetReadHandler(0x6000,0x7FFF,0)` → `ANull`（M49，:722；`fceu.cpp:304-305`） | `InstallRead` 的 aux=0 固定为 `CartBR` | 无法表达装空 handler | 新 handler id 22 | **必须**（小） |
| 5 | 板初始化输入：`GenMMC3_Init` 五参数（:362）· 掩码改写（:369-371）· `PRGsize[1]` / `CHRsize[1]`（:1249,1258）· `UNIFchrrama`（:326,579,596,1349）· `CRC32`（:394-401,444） | `MapperSpec` 全无这些字段 | 输入面缺失 | spec 扩字段（ABI 递增）· 或 C++ 折算成 board / option 位 | **必须** |
| 6 | chip 注册与内存：`SetupCartPRGMapping`（:377）· `SetupCartCHRMapping`（:806 等 9 处）· WRAM / CHRRAM 分配 · `FCEU_MemoryRand`（:349,353）· `addSaveGameBuf`（:383）· `FCEU_CheatAddRAM`（:339,343） | 现有桥就把 chip 分配与填充放在 C++ Init；`CheatRam` op 13 已有；`SetChrMappingWritable` **不能装新缓冲**（`mapper_rust_exec.cpp:224-230`） | 装新 CHR 缓冲无 op | 留 C++ Init（同现有桥模式）；仅 power 时的 `FCEU_MemoryRand` 需 C++ thunk | 可留 C++ 侧 |
| 7 | IRQ：`ClockMMC3Counter` 读 `scanline()` / `timestamp()`（:255-256）· `X6502_IRQBegin` / `End(FCEU_IQEXT)`（:269,227,833）· 三种 hook（:276-290,394-401）· `isRevB`（:101,485,857） | ABI 无 tick / hb 入口，无设 hook 的 op，无 IRQ 引擎调用 | 缺「扫描线回调入口 + 计划/IRQ 判定 + hook 安装」 | 新 `fceux11_mapper_event` + `IrqBegin` / `IrqEnd` op + C++ hook 持有者（**r3 = a 已定；Q2-b 已否决**） | **必须**（r3 = a） |
| 8 | PPU 钩子：`TKSPPU`（:1496,1504）· `M165PPU`（:1031）· `M165CWM` 读 `MMC3_cmd` / `DRegBuf`（:1006-1011） | 无 PPU 回调入口 | 缺 PPU 事件入口（该钩子会改映射） | 同 #7 增设 `PpuChrRead` 事件（**r3 = a 已定**） | **必须**（r3 = a） |
| 9 | 状态块：`MMC3_StateRegs`（:88-98）· 各板 `EXPR`(1–5) · `KTEX`（:387）· `CMDI`（:863）· `PPUC`（:1497,1505）· `CHRR` / `WRAM` · `mmc3opts` / `kt_extra` / `TKSMIR[8]` / `m114_perm[8]` | `MapperInit` 只有 `latche_ptr`(1–2B) + `dipswitch_ptr`(1B) + `wram` | 多单元、多变长、多 tag 共享状态无机制 | cells 表（ABI 递增）· 或 C++ 拉指针注册 | **必须** |
| 10 | 读 handler：`M12Read` / `M115Read` 返回 `EXPREGS[2]`（:464-466,894-895）· `M45Read` 读 `g_cpu...DB`（:613-619）· `MAWRAMMMC6` / `MR254WRAM` 读 `WRAM`（:321,1435-1440） | handler-id + `Env` 表机制已有；C++ handler 可直接读共享指针 | 需在 22+ 段分配新 id；handler 读 Rust 状态依赖 #9 | 读 handler 留 C++ 桥表（与 addrlatch 同法）· 新增数值 id | 可用现有机制（依赖 #9） |
| 11 | 写 handler：`MMC3_CMDWrite` / `MMC3_IRQWrite`（:164,220）· `KT008HackWrite`（:233）· `M12Write`(:459) · `M37Write`(:510) · `M44Write`(:553) · `M45Write`(:602) · `M47Write`(:666) · `M49Write`(:705) · `M52Write`(:748) · `M114Write` / `M114ExWrite`(:826,838) · `M115Write`(:884) · `M134Write`(:957) · `M249Write`(:1392) · `M250Write` / `M250IRQWrite`(:1414,1418) · `M254Write`(:1442) · `M406CMDWrite` / `M406IRQWrite`(:1526,1530) · `Mapper196Write` / `WriteLo`(:1146,1156) · `UNLMaliSBWrite`(:1188) · `GN45Write0` / `GN45Write1`(:1307,1317) · `MBWRAMMMC6`(:317) | `fceux11_mapper_write(ctx, addr, val, bus_value, plan)` 已有 | 分支到各板 `pwrap` / `cwrap`（现为函数指针 :104-106） | Rust 侧按 board code 放 sync 函数，wrap 变数据 / 字段 | 可用现有机制（Rust 侧重构） |
| 12 | 生命周期：`GenMMC3_Init` / `Power` / `Close` / `RegReset` / `GenMMC3Restore`（:325-402）· `M4Power`(:413) · 各板 Power / Reset · `Mmc3BaseCart` / `Mmc3Cart` 的 on_power / on_reset / on_close | begin / power / reset / resync 入口已有（`resync` 对应 StateRestore） | 需给 `enum Board` 加族与分派臂（非加性） | 新增族 + 表驱动分派（§2.6） | 必须接线 |
| 13 | hook 清理：`on_close` / `release_mapper_resources` 置空（`mmc3_base_cart.cpp:41-43` · `mmc3.cpp:1614`） | 现 `on_close` 为 no-op（映射侧无 hook） | 若 Rust 接管需保证 C++ 仍管理 hook 生命周期 | 保留在 C++ 桥 `on_close` / Init | 可留 C++ 侧 |

### A.4 基线读数

见 §1.8。**P0 必须回填**：25 个 MMC3 金标的 SHA256、`ctest -LE perf` 的实际生成数（条件块）、各指纹测试的用例数 / 断言数实测值、`bench_full_frame` 的本机读数。

### A.5 未确认项（P0 必须逐条确认，不得当作事实使用）

1. `CartInfo_PowerForward` / `ResetForward` 覆盖 `info->Power` / `info->Reset` 的机制**未在 `ines.cpp` 验证**（仅见 `mmc3.cpp:1598-1728` 与 `mmc3_variants_carts.h:54-110` 的注释）。
2. `mmc3opts`（只 OR，`:80,374,382`）与 `isRevB`（默认 1，仅 12 / 114 置 0 不恢复，`:101,485,857`）的**跨载入泄漏运行时影响未测**。
3. `SetReadHandler(...,0)` → `ANull` 的**返回值语义未读**。
4. `addr_latch_read_handler`（`mapper_addrlatch_rust.cpp:224-241`）**是否有外部调用方未核**。
5. UNIF 板（`TBROM` … `HKROM` / `UNLMaliSB`，`mmc3.cpp:1464-1531,1180-1210`）的**装载入口未读**。
6. 三套状态布局（`MMC3_StateRegs` / `Mmc3Cart` 17B / `Mmc3BaseCart` 16B）与金标体长的对应**未运行验证**（33B / 32B 文件与 17 / 16 字节体的解释来自源码推断）。
7. `add_test` 68 / `-LE perf` 67 是**文本统计**，条件块下实际生成数待构建确认。
8. 断言数中 615 来自 JSON `_comment` **自证**；addrlatch 的约 47 是**推导值**。
9. `mmc3.cpp` 的 Init 计数 **41 vs 42** 的 1 之差未定位。
10. sachen 家族的金标与 byte-diff 覆盖**未核**（若将来排期）。