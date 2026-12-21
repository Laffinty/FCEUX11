# FCEUX11 — MMC3 家族 Rust 迁移与 mapper 框架扩容 · 构建计划

> **STATUS：已收口归档（2026-12-17 立项 r1 → 2026-12-21 r9 收口；内容冻结）** ——
> P0 ✅（r5）· P1 ✅（r6，ABI rev 4 → 5）· P2 ✅（r7，试点 4 / 165 / 134）· P3 ✅（r8，其余 37 Init）·
> P4 ✅（r8，双路径收口 + 外部板迁移计划立项）· P5 ✅（r9，守卫/出口复核 + B.2 八条订正落地）·
> P6 ✅（r9，CHANGELOG `[2.1.4]` + AGENTS 治理表 + tests.json + 版本 **v2.1.4** + 本计划移入 `docs/history/plans/`；
> `web/` 按业主指示未改；**未打 tag / 未建 Release / 未 push**，本地已提交待业主指示）。
> **终态实测**：`ctest -LE perf` **70/70** · mapper crate **177/0** · `mapper_load_test` **PASS**（A1 名单 43）·
> `unif_load_test` 54/0 · `mapper_byte_diff` 175 案 169/6/0 · golden 64/615/47/219 · `mmc3.cpp` 1655 → 449 行 ·
> 许可证头 EXIT=0 · 7 条变异腿（M1–M7）红→还原绿。
> ⚠️ 原 r4 裁决 Q7 = b（不动版本号）；业主 2026-12-21 明示将版本定为 **v2.1.4** 并完成收口，本次按业主指示覆盖 Q7 的版本动作。
>
> **沿革**：立项（2026-12-17，r1）→ r2（Q1）→ r3（Q2）→ r4（2026-12-17，业主授权逐项裁决 Q3–Q7）→ r5（2026-12-17，P0 清点与基线完成，见 §十一 附录 B）→ r6（2026-12-17，P1 框架扩容落地——ABI rev 4 → 5，见 §十二 附录 C）→ r7（2026-12-18，P2 试点三板落地——mapper 4 / 165 / 134，见 §十三 附录 D）→ r8（2026-12-20，P3+P4 落地——其余 37 Init 全迁 Rust、双路径收口与外部迁移计划立项，见 §十四 附录 E）→ r9（2026-12-21，P5/P6 收口 + 版本 v2.1.4，见 §十五 附录 F）。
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

- **容量（r4 = a 已裁决）**：`MAX_PLAN_OPS` 16 → **32**（`Plan` = 4 + 32 × 12 = 388 字节，仍可栈上持有、无分配、无生命周期问题）。生成头常量、执行器 `static_assert`、Rust 布局锁三处同步。**否决 b（拆多段）**：会破坏「执行器遇错即停、绝不部分施加」的语义并引入多 plan 生命周期；**否决 c（组合原语）**：会把 bank → 页指针的掩码数学搬进 Rust，违反「掩码数学只有一份 C++ 实现」的不变式。**余量锁口径**（建议，待 P0 实测校准）：实测单 plan 最大 op 数 ≤ `MAX_PLAN_OPS − 4`（当前估算最坏 26 ≤ 28）。**r7 实测更正（P2）**：真实最坏 **30**（mapper 165 power：5 通用 + 4 WRAM + 4 FixPRG + 8 次 cwrap × 2 CHR op + 1 mwrap），仍 ≤ 32；预留口径由 −4 修正为 **−2（30 ≤ 30）**，`MAX_PLAN_OPS` 维持 **32**（Q3=a 不变），Rust 余量锁同步更新。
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

**r6 闭合情况**：P1 已闭合 16 条（op 16 / 17–19 映射 / IrqBegin / IrqEnd · 容量上限 · cells 上限 · 标签顺序 · 进程级 cell 初值与存活 · 分派表 · 事件常量与校验 · 单向性守卫 · ANull · HookHolder 释放 · 共享桥模板 · 32 槽执行）；**「hook 变体选择」与 op kind 22 / 23 尚无实现对象，顺延 P2**（见附录 C.4 / C.5）。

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
- `boards/mmc3/events.rs` —— 事件入口的 kind 分派（hb / ppu-chr-read）。**r6 实况**：P1 的 `events.rs` 只放事件/变体常量与 `is_known_event_kind`；kind 分派在 `MapperBoard::event`（现有三族为空 plan），板级实现随 P2 落地。
- `state_cells.rs` —— 通用 N 格状态单元（`latche` / `dipswitch` 作为特例）。
- `dispatch.rs` —— 表驱动分派（替代 `enum Board` 的逐臂 match）。
- `plan.rs` / `core/mod.rs` / `ffi.rs` —— op 表扩到 23、容量 32、spec 扩字段、新增 `fceux11_mapper_event`。

### 3.3 C++ 侧结构（建议）

- `src/mapper_mmc3_rust.{h,cpp}` —— 41 个已迁板的蹦床 + 注册 + 事件转发（**不含映射决策**）；外部 28 个文件继续用 `mmc3.cpp` 的 legacy 内核。
- `src/mapper_rust_bridge.{h,cpp}` —— 共享桥模板（三族 + MMC3 共用）。
- `src/mapper_rust_exec.{h,cpp}` —— 执行器扩 op kind 16–23 / handler id 22 / 事件入口；未知仍硬错。**r6 实况**：执行器已实装 op kind 16–21 + handler id 22（22/23 未加，R6）；事件入口是 Rust ABI 符号 `fceux11_mapper_event` + C++ `HookHolder`，不在执行器内。
- `src/boards/mmc3.cpp` —— 迁完后 = 41 个蹦床 / 注册 + **原样保留的 legacy 内核**（仅供 28 个外部文件）；`mmc3.h` / `mapinc_mmc3.h` 的导出符号**不动**（外部板依赖）。

### 3.4 ABI rev 5 形状（**P1 已定稿；实测形状与读数见 §十二 附录 C**）

| 面 | 现状（rev 4） | rev 5（**P1 实测形状**） |
|---|---|---|
| `MapperSpec` | 32 字节，11 字段 | **52 字节**：新增 `crc32`@32 · `prg_kb`@36 · `chr_kb`@40 · `wram_kb`@44 · `unif_chrram`@48 · `split_prg_chip`@49 · `split_chr_chip`@50（`_pad2`@51）；既有字段偏移不变；显式 battery 复用既有 `battery` 字段 |
| `MapperInit` | 48 字节（ctx / wram / wram_len / latche_len / latche_ptr / dipswitch_ptr / bus_conflict / wram_enabled / battery / mapper_number） | **64 字节**：`cells`@48 + `cell_count`@56 + `_pad2`@60（`latche_ptr` / `dipswitch_ptr` 保留为特例）；`MapperCell` 24 字节 `{ptr, len, _pad, tag}`，上限 `FCEUX11_MAPPER_MAX_CELLS = 24` |
| 符号 | 9 个（probe / create / begin / power / write / resync / reset / snapshot / close） | **11 个**：增 `fceux11_mapper_event`（**r3 = a 必需**）+ `fceux11_mapper_process_cell`（进程级 cell 访问）；`ABI_REVISION` 4 → 5 |
| op kind | 1–15（9 与 10 被执行器拒绝） | **16–21 已实装**（4 映射 + IrqBegin/IrqEnd）；22 / 23（`SetupPrgMapping` / `SetupChrMapping`）按 R6 未加；9 / 10 **继续拒绝**（D2）；当前连续无洞锁为 `1..=21` |
| handler id | 0 / 1 / 16–21 | **增 22（`ANull`）已实装**（执行器特判 `SetReadHandler(a,b,nullptr)`）；**P2 增 23–26**（MMC3 CMD / IRQ / KT008 / M134 写 handler）；**P3 增 27–54**（其余 23 个写 handler + 5 个读 handler，执行器 `static_assert` 全表钉死） |
| `MAX_PLAN_OPS` | 16 | **32**（`Plan` = 4 + 32×12 = 388 字节） |
| 分派 | `enum Board` + 逐臂 match | **`MapperBoard` trait + `Family` 表**（`nrom` / `datalatch` / `addrlatch` 三行，首命中，未知 → `BadSpec`） |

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

**r6 状态（2026-12-17）**：P1-a..e 全部落地，实测与变异腿见 §十二 附录 C。出口第 1 条（三族逐字不变）✅；第 2 条（变异腿）✅ 16 条；**第 3 条（性能 A/B）⚠️ 未完全达成** —— P1 不迁板，legacy vs Rust 没有对照对象，本轮只入档框架开销读数（P0 46.105 ms → P1 44.120 ms），**legacy vs Rust A/B 顺延 P2 首板**（待业主确认）。同因顺延的还有：§2.8 的「hook 变体选择」变异腿（P1 只有常量与生成头锁）、G12 的 ② legacy 侧同名静态量改访同一地址 / ③ 同进程二次装载用例。

### P2 · 试点（3 板）

- **mapper 4**：17 字节状态体 · 25 个金标之首 · 12 条冻结 blargg 失败直接相关 · `CRC32` 选 hook 变体 · Low-G-Man 的 `ws = 0` 分支。
- **mapper 165**：`PPU_hook` 重度用户（`M165PPU` / `M165CWM`），验证事件通道。
- **一个未注册号**（134 或 196）：验证单一拓扑 + A1 名单同步 + 16 字节默认状态体。

**出口**：三板指纹全绿 · 12 条 blargg 冻结失败逐字不变 · 25 个金标零漂移 · `mapper_load_test` A1/A2/A5 绿。

**r7 状态（2026-12-18）**：P2 试点三板已落地并全部门禁通过（附录 D）：mapper 4 / 165 金标状态体逐字匹配 `mmc3.bin` / `mapper165.bin`；134 已注册并加载（16B 默认体）；`ctest -LE perf` 69/69；A1 名单 48→47；A2/A5 观测点随 Rust 路径同步；legacy vs Rust A/B 补做（优化后 full_frame +0.23%、hq +0.57%，预算 ≤+2% 内）；P1 顺延的 hook 变体选择变异腿与 G12 ②③ 已闭合。

### P3 · 族内扩面（`mmc3.cpp` 剩余 38 个 Init）

分三批，每批配指纹用例与变异腿：

1. **已注册且有金标**：12 / 37 / 44 / 45 / 47 / 49 / 52 / 74 / 76 / 114 / 115 / 118 / 119 / 192 / 194 / 195 / 198 / 205 / 245 / 249 / 250 / 254 / 406；
2. **未注册**：134 / 196 / 197 + `GN45`（361 / 366）—— 同步把本族号移出 `kUnregisteredBoardPowerMappers`（48 → 相应收窄）；
3. **UNIF-only 11 个 Init**：`UNLMaliSB` / `TBROM` / `TEROM` / `TFROM` / `TGROM` / `TKROM` / `TLROM` / `TSROM` / `TLSROM` / `TQROM` / `HKROM` —— 经 `UnifMapperEntryRegister` 注册（sentinel 编号，按号寻址仍不可达）。

**出口**：41 个 Init 全部单一拓扑；**已迁路径**内不再有映射决策（legacy 内核仅服务 28 个外部文件，见 P4）。

**r8 状态（2026-12-20）**：剩余 37 个 Init 全部落地（含 191、196/197/361/366 与 11 个 UNIF-only sentinel；134 已在 P2 迁完，P3 清单中重复列出的一项已按实际执行修正），见 §十四 附录 E。

### P4 · 双路径并存与外部耦合面（r2 = B）

- **保留 legacy 内核**：`GenMMC3_Init` / `GenMMC3Power` / `MMC3RegReset` / `FixMMC3PRG` / `FixMMC3CHR` / `MMC3_CMDWrite` / `MMC3_IRQWrite` 与共享静态量、`pwrap` / `cwrap` / `mwrap` 原样保留；`mmc3.h` / `mapinc_mmc3.h` 导出不动。
- **切分已迁路径**：41 个已迁 Init 改走 `mapper_mmc3_rust` 蹦床；它们在 `mmc3.cpp` 里的 wrap 函数与板级逻辑迁入 Rust profile / sync 后**删除**。
- **双路径互不污染**：同进程交替装载（已迁板 ↔ 外部板）用例；`mmc3opts` / `isRevB` 这类跨载入静态量在两条路径上的行为差异**显式登记**（与 Q5 一并裁决）。
- **外部板迁移计划立项**：为 26 个板文件（34 个 Init）另立计划，作为判据①的补偿承诺；本计划只登记范围与顺序，不动手。

**出口**：28 个外部文件编译通过且行为逐字节不变（175 案 byte-diff 零漂移 + 交替装载用例全绿）；legacy 调用方计数 == 28（G7）。

**r8 状态（2026-12-20）**：已迁路径切分完成（`mmc3.cpp` 从 1655 行收缩到 449 行：只剩 legacy 内核 + 116/199 的外部注册/on_power）；双路径交替装载用例（Rust 12 ↔ legacy 116/199 → Rust 37）全绿；`mapper_load_test` A1 名单 47→43（196/197/361/366 注册）；外部板迁移计划已立项（§八 登记项 5 指向 `docs/plans/FCEUX11-外部MMC3派生板迁移-构建计划-2026-12-20.md`），见 §十四 附录 E。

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
| 性能（**r4 = b：只量化，不新增硬门禁**） | A/B 差值入档 | `bench_full_frame`：**P0 冻结实测 46.105 ms**（`baseline_v1.10.json` 参考值 68.685 ms；ROM = `fixtures/mapper_mmc3.nes`） | P1 末做 legacy vs Rust 的 A/B（三项 bench）；**建议预算 ≤ +2%（建议值，待实测校准）**；超预算触发 R2；不改 `-LE perf` 排除集。**r6 实况**：P1 无迁板对象，未做 legacy vs Rust A/B，仅框架开销读数 46.105 → 44.120 ms 入档，**A/B 顺延 P2 首板**（待业主确认） |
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
5. **外部 26 个 MMC3 派生板文件（34 个 Init）的迁移计划 —— 判据①的补偿承诺**（r2 已定）：本计划收口前必须立项，否则「整族清零」永远不成立。**（r8 已立项：`docs/plans/FCEUX11-外部MMC3派生板迁移-构建计划-2026-12-20.md`；G7 实测当前调用方为 28 个 `.cpp` = 27 个板文件 + `mmc3_base_cart.cpp`，另 `116.cpp` 例外）**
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
| **r5** | 2026-12-17 | **P0 清点与基线完成**（§十一 附录 B）：逐条复核 §一 读数（含 Init 41 vs 42 定位、§1.9 八条偏差核定、§A.5 十项未确认项逐条确认）· 41 Init 逐板维度表 · op 需求表 + 手抄 op 级期望表 · 基线冻结（构建 EXIT=0 + license check · `ctest -LE perf` 67/67 · CI 两条 cargo 全绿 · `mapper_byte_diff` 175 案 169/6/0 · 25 金标 SHA256 · `bench_full_frame` 46.105 ms）。**未写任何实现代码；`git diff` 仅 `docs/plans/`；版本号未动；未 push / 未 tag / 未发版。** |
| **r6** | 2026-12-17 | **P1 框架扩容落地（ABI rev 4 → 5，未迁任何板）**（§十二 附录 C）：**P1-a** `MAX_PLAN_OPS` 16→32 · op kind 16–21（4 映射 + IrqBegin/IrqEnd）· handler id 22 `ANull` · D2 kind 9/10 维持拒绝 · 执行器 static_asserts + `Plan` 388B；**P1-b** `MapperCell`(24B) / `MapperInit` cells 表（64B，偏移 48/56）· `StateCells` 上限 24、地址稳定、tag 保序 · 进程级 cell（`mmc3opts` 1B/初值 0、`isRevB` 4B/初值 1）经 ABI 暴露且不入 ex-state · `register_cells` 助手；**P1-c** `MapperSpec` 52B 增 crc32 / prg_kb / chr_kb / wram_kb / unif_chrram / split_prg_chip / split_chr_chip（掩码改写 D1=b 留 C++ Init）；**P1-d** `fceux11_mapper_event`（kind 1 HBlank / 2 PpuChrRead；未知 kind 硬错）· `HookHolder` · hook 变体 id 常量 · 单向性守卫；**P1-e** 表驱动 `MapperBoard` trait + `Family` 表 · 共享桥模板 `mapper_rust_bridge.{h,cpp}`（三桥重写、四文件 ABI 调用点）· addrlatch 重复开关改为同一 `kReads` 表派生查询（`addr_latch_read_handler` 保留因两测试调用，P0「零调用方」修正为 src-only）。门禁：构建 EXIT=0 · license 678/58 OK · `ctest -LE perf` **68/68**（新增 `mapper_p1_framework_test` 58/0，原 67 项零回归：64/615/47/219、byte_diff 175 = 169/6/0）· CI 两条 cargo EXIT=0（mapper 152/0）· `bench_full_frame` **44.120 ms**（P0 46.105 ms）· **16 条变异腿红→还原绿全闭合**。⚠️ **P1 出口第 3 条（legacy vs Rust 性能 A/B）无迁板对象**：本轮只入档框架开销读数（46.105 → 44.120 ms）；A/B、「hook 变体选择」变异腿、G12 的 ② legacy 侧同址访问 / ③ 二次装载用例均**顺延 P2 首板**（待业主确认）。**未动版本号；未 push / 未 tag / 未发版。** |
| **r7** | 2026-12-18 | **P2 试点三板落地（mapper 4 / 165 / 134；其余 38 Init 仍走 legacy）**（§十三 附录 D）：新增 Rust `boards/mmc3/`（状态机 / cells / IRQ / 事件 / 快照 / 单测）· 新 handler id 23–26 · C++ `mapper_mmc3_rust.{h,cpp}`（蹦床、三板注册、写/事件转发、hook 持有、WRAM/CHRR/EXPR 注册）· `mmc3.cpp` 进程级 cell 同址别名（G12 ②）并删除三块已迁板的 legacy 代码/`Mmc3Cart`/`Mapper165Cart` · 134 注册（A1 名单 48→47，16B 默认状态体）· `mapper_load_test` A2/A5 观测点同步 · 新增 `mapper_mmc3_p2_test`（40/0）。读数：构建 EXIT=0 · license 680/58 OK · `ctest -LE perf` **69/69**（新测试 +1）· golden 64/615/47/219 不变 · byte_diff 175=169/6/0 · cargo mapper **166/0** · CI 两条 cargo EXIT=0 · **legacy vs Rust A/B：优化后 full_frame +0.23%、hq +0.57%**（均由 +3.35% 经热路径优化压至预算内）· P2 变异腿 3 条红→还原绿 + P1 顺延 hook 变体腿闭合。**版本号未动；未 push / 未 tag / 未发版。** |

| **r8** | 2026-12-20 | **P3+P4 落地（其余 37 Init 全迁 Rust；双路径收口；外部迁移计划立项）**（§十四 附录 E）：P3 补齐 191 / 196 / 197 / 361 / 366 与 11 个 UNIF-only sentinel（306–316）共 37 个 Init（134 已在 P2）；Rust `boards/mmc3` 扩为 42 个板码（31 iNES 号 + 11 sentinel），新增 handler id 27–54（23 写 + 5 读）与执行器 static_assert 全表；`StateCells::add_view`（EXPR 暴露长度 = legacy AddExState 长度、后备容量 8）解决未保存 EXPREGS[2]/[5] 的 C++ 读 handler；Power 计划去重（M49/M52 冗余首 reset 折叠、M245 FixCHR 末次 FixPRG 合并）使全 42 板码单 plan ≤ 32（最坏仍 165 = 30）；C++ 桥 profile 表覆盖全部 41 Init（含 M205 split flag），读 handler 4 个 + MMC6；P4 删除 `mmc3.cpp` 全部板级 legacy 实现（1655 → 449 行，只剩内核 + 116/199 接线）、`mmc3_variants_carts.h` 只剩 Mapper116Cart/Mapper199Cart、`registry.cpp` 406 回退改 Mmc3RustCart；`mapper_load_test` A1 47→43、A2/A-1 观测点迁到 Rust 状态（savestate chunk + 读 handler）；外部板迁移计划立项文档已建；新增 `mapper_mmc3_p3_test`（73/0）。读数：构建 EXIT=0 · license 680/58 OK · `ctest -LE perf` **70/70**（78.22 s）· golden 64/615/47/219 不变 · byte_diff 175 = 169/6/0 · cargo mapper **177/0** · CI 两条 cargo EXIT=0（根 crate 303/20 ignored）· **7 条变异腿**（M1–M7）红→还原绿全闭合。**版本号未动；未 push / 未 tag / 未发版。** |

| **r9** | 2026-12-21 | **P5/P6 收口 + 版本 v2.1.4**（§十五 附录 F）：P0 §B.2 八条订正全部落地（`mapinc_mmc3.h` / `mmc3.cpp` / `mmc3_base_cart.h` / `mmc3_variants_carts.h` / `mmc3_cart.h` 注释、`tests/tests.json` 标题 175 cases / 158 unique / 152 golden、`AGENTS.md` datalatch 行 40 用例 / 615 断言、历史 addrlatch 计划 `mmc3.cpp` 1866 行（非空行 1612））；P5 出口复核（G7 ① 已迁 Init 零调用 / ② legacy 调用方 == 28 / ③ 已迁路径零映射调用；G1–G12 守卫在位；M1–M7 变异腿已闭合）；P6 收口：CHANGELOG `[2.1.4]`（含 Known limitations）、`AGENTS.md` 治理表新增本计划行 + docs/plans 说明 + 门禁 70 项 / mapper crate 177、`tests/tests.json` 标题、版本 **v2.1.4**（`version.h` PATCH 3→4，NUMERIC **20104**，`FCEU_VERSION_STRING` / `FCEU_DISPLAY_VERSION` 同步；`CMakeLists.txt` 2.1.4；readme 徽章 v2.1.4）、本计划移入 `docs/history/plans/`（内容冻结）。`web/` 按业主指示未改；**未打 tag / 未建 Release / 未 push**（本地提交）。终态：构建 EXIT=0 · license 680/58 OK · `ctest -LE perf` **70/70** · mapper crate **177/0** · golden 64/615/47/219 · byte_diff 175=169/6/0。 |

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
---

## 十一、附录 B · P0 清点与基线（2026-12-17 实测）

> 执行基线：`main` @ `5823f3a`（r4 计划提交；父提交 = `0cab6b9`）。本附录读数为 **2026-12-17 本机实测**（工具链：VS 2026 / MSVC 14.52.37025 / Ninja / Release；Rust 1.100.1）。
> **（P0 时点口径）未写任何实现代码；`git diff` 仅限 `docs/plans/`（本文件）** —— r6 之后工作树已含 P1 实现，见 §十二 附录 C。构建与门禁命令见 B.4。
> P0 出口自检见 B.8。

### B.1 §一 读数逐条复核

| 条目 | 计划读数 | P0 实测 | 结论 |
|---|---|---|---|
| §1.1 `mmc3.cpp` 行数 | 1866 | 1866 总行（非空行 1612，见 B.2-8） | ✓ |
| §1.1 Init 计数 | 41（另一路统计 42） | 定义 41；若含 `GenMMC3_Init` 则唯一函数名 42（文本匹配 43 = 41 个板 Init 定义 + 1 个前向声明 + 1 个 `GenMMC3_Init` 定义） | ✓；1 之差 = `GenMMC3_Init`（A.5-9 关闭） |
| §1.1 覆盖面 | 31 个 iNES 号（GN45 占 361/366）+ 16 个 UNIF 板名；UNIF-only 11 Init / 13 板名 | 同（映射表逐条核对 `ines_bmap.h` / `unif_bmap.h`） | ✓（UNIF-only 的 13 板名含别名 TFROM→TR1ROM、TLROM→TVROM） |
| §1.1 全族 Init | 约 75（`mmc3.cpp` 41 + 外部 34） | 外部 34（26 板文件 32 + `a9746.cpp` 1 + `116.cpp` 1） | ✓ |
| §1.1 已注册 | `mmc3.cpp` 内 28 条 + 外部 6 条（121 / 187 / 189 / 176 / 123 / 14） | 同；`mmc3.cpp` 的 28 条含 116（`UNLSL12_Init`）与 199（`Mapper199_Init`）两个**外部** Init，故 41 个 Init 中注册 26 个 | ✓ |
| §1.1 未注册 | 与 48 号名单交集 13 个 | 134 / 196 / 197 / 208 / 215 / 219 / 238 / 258 / 259 / 260 / 268 / 361 / 366 = 13；48 条名单原样 | ✓ |
| §1.1 UNIF 注册现状 | 仅 `addrlatch.cpp:147-159`（4 条）与 `datalatch.cpp:496`（1 条）；本族 0 | grep `UnifMapperEntryRegister` 同 | ✓ |
| §1.2 include 面 | `mapinc_mmc3.h` 27 文件；`mmc3.h` 29 文件；并集 29 个 `.cpp` | 27 / 29 / 29 | ✓（28 个外部 `.cpp` = 26 个含 `mapinc_mmc3.h` + `a9746.cpp` + `mmc3_base_cart.cpp`） |
| §1.2 调 `GenMMC3_Init` | 27 个文件 | 27（121…t-227-1，不含 `mmc3_base_cart.cpp`） | ✓ |
| §1.2 引用面 | 「约 40 个文件」引用内部符号 | **更正**：28 个外部 `.cpp` 全部引用至少一个共享符号；全 `src` 文本提到这些标识符的 `.cpp` 为 **72** 个（含无关板复用同名 `EXPREGS` / `A000B` 等） | 以 28 外部 + `mmc3.cpp` 为真实耦合面 |
| §1.2 `116.cpp` 例外 | 只含 `mapinc_bus.h`，自带 `mmc3_regs` / `IRQCount`，经 power / 注册耦合 | 同（`116.cpp:42-44,284`；`mmc3.cpp:1692` `UNLSL12Power` 与 `:1790` 注册） | ✓ |
| §1.3 共享内核导出面 | `mmc3.h` 49 行；未声明项 `WRAM` 族 / `kt_extra` / `m114_perm` / `GenMMC3Close` | 同（`kt_extra:70`；`WRAM` 族 `:71-76`；`GenMMC3Close:356` static；`m114_perm:813`） | ✓ |
| §1.4 差距 1–7 | 4 映射 op 缺 · 容量 16 · cells 缺 · spec 缺 · 事件缺 · ANull 缺 · 分派非加性 | 全部实测确认；D2：kind 9/10 拒绝在 `mapper_rust_exec.cpp:162-168`（原计划 :155-164 微差）；`MI_0 = 2`（`cart_class.h:91`；`cart.h:158`） | ✓（坐标微差已记） |
| §1.5 容量估算 | power 22–26 op | 静态分解：`FixMMC3PRG` 4 + `FixMMC3CHR` 8 + `mwrap` ≤1 = 12–13；`GenMMC3Power` ≈ 9–12 → 合计 22–26 量级；精确值待 P1 实现实测 | ✓ 估算合理 |
| §1.6 桥行数 | 223 / 341 / 376 | 同 | ✓ |
| §1.6 重复开关 | `mapper_addrlatch_rust.cpp:224-241` | 实为 `:183-200`（`addr_latch_read_handler`）；且全 `src` **无任何调用方**（仅 `mapper_addrlatch_rust.h:66` 声明） | 坐标更正；A.5-4 关闭 |
| §1.7 金标 | 25 个（`mmc3.bin` 17B 体 + 其余 24 个 16B 体） | 同；缺 134 / 191 / 196 / 197；GN45(361/366) 与 UNIF 板无金标；另有外部 `116.cpp` 的 `mapper116.bin`（全 MMC3 号金标 26 个） | ✓ |
| §1.7 byte-diff | 175 条表中本计划口径 40 条 / 25 个去重名（15 个重复名） | 表 175 条 / 去重 158；本口径 40 / 25 / 15 重复 ✓；含外部 116 则 42 / 26 | ✓ |
| §1.7 blargg | 12 条冻结（0x03/0x02/0x04/0x09/0x02/0x02 各两条；`eventually_pass=true`、`runppu=false`）+ 18 条 manifest；`mmc3_irq_1..6` 不在 known_fail | JSON 逐条同 | ✓ |
| §1.7 F11QA | `kgmqa-035/036`（advisory）· `069/075`（blocking）在冻结基线为 true | 冻结基线 4 键全 True；`tests.json` 4 条 title / kind / failure_means 同 | ✓ |
| §1.7 既有覆盖 | `golden_savestate_hashes.json:14` · `golden_hashes.json:14` · `ppu_frame_diff_test.cpp:54` · `cart_class_test.cpp:158` · `mapper_reset_test.cpp:18` | 14 / 14 / 54 ✓；`cart_class_test.cpp` 的 MMC3 用例 `test_mmc3_on_close_releases_irq` 起于 `:150`（:158 在其内部，微差）；`mapper_reset_test.cpp:18` ✓ | ✓（坐标微差） |
| §1.7 无专项 mmc3 测试 | 无 | `tests/f11qa/boards/` 下无 mmc3 专项文件 | ✓ |
| §1.8 add_test | 68 / `-LE perf` 67（文本统计） | 文本 68 / 67；`ctest -N` 实际生成 **68 / 67** | ✓ |
| §1.8 `fceux11-mapper` #[test] | 131 | 源码 131；`cargo test -p fceux11-mapper` **131 passed / 0 failed** | ✓ |
| §1.8 `mapper0_golden_test` | 8 用例 / 64 断言 | 运行输出 Passed: 64 / Failed: 0（8 用例） | ✓ |
| §1.8 `mapper_latch_golden_test` | 40 用例 / 615 断言 | fixture `_comment` 自证 40 cases；运行 Passed: 615 / Failed: 0 | ✓ |
| §1.8 `mapper_addrlatch_golden_test` | 5 板 / 约 47（推导） | 运行 Passed: 47 / Failed: 0 | ✓（推导值实测确认） |
| §1.8 `mapper_addrlatch_fingerprint_test` | 18 板 / 162 步 | 18 板 × 9 步 = 162 ✓；运行时断言 **219 passed** | ✓（步数≠断言数口径已分列） |
| §1.8 `unif_load_test` | 31 处 `check(` | 源码 31 ✓；ctest 绿 | ✓ |
| §1.8 `mapper_load_test` | 主装载表 10 例 + 约 20 项附加 | 主表 10 条（含 `mapper_mmc3_191_nonpow2.nes`）✓；A1 起 `:254` / A2 起 `:624` / A5 起 `:1338`；ctest 绿 | ✓ |
| §1.8 `golden_mapper/*.bin` / `mapper_*.nes` | 152 / 196 | 152 / 196 | ✓ |
| §1.8 `mapper_byte_diff` 运行 | 175 案 169 pass / 6 skip / 0 fail | 运行 Summary：Total 175 / Passed 169 / Skipped 6 / Failed 0 | ✓ |
| §1.9 八条文档偏差 | 8 条 | 全部复核（订正文本见 B.2） | ✓（2 条含坐标微差） |
| §1.10 备选家族对照表 | 表 | 仅快查 sachen 覆盖（A.5-10）；其余家族读数不在本计划迁移范围，未复测 | 未核（不阻塞） |

### B.2 §1.9 八条文档偏差的核定与订正文本

> **出口约束**：P0 的 `git diff` 只允许 `docs/plans/`，因此源文件注释 / `tests.json` / `AGENTS.md` / 历史计划的落地修改**不在 P0 提交内**；
> 下表给出**逐条核定的权威订正文本**，落地随 P4/P6 提交时照抄。**均只改文档/注释，不改行为。**

| # | 位置（实测） | 核定事实 | 订正文本（权威） | 落地 |
|---|---|---|---|---|
| 1 | `src/boards/mapinc_mmc3.h:19`（计划写 :20） | 注释 `// Used by the 68 MMC3-derived mappers.`；实测 include 该头 27 文件（26 板 + `mmc3.cpp`），全族 Init 75（41 + 34），「68」无法对账 | `Used by the 26 MMC3 board files plus mmc3.cpp (27 translation units); family total 75 Init (41 in mmc3.cpp + 34 in external board files).` | 源注释：随 P4；口径查证仍留 §八 登记项 7 |
| 2 | `src/boards/mmc3.cpp:23-25` | 顶部注释只列 19 个 iNES 号（4,12,44,45,47,49,52,74,114,115,116,118,119,165,205,245,249,250,254），漏 37 / 76 / 134 / 191 / 192 / 194 / 195 / 196 / 197 / 198 / 406 与全部 UNIF 板；实测覆盖 31 iNES 号 + 16 UNIF 板名 | `iNES mappers 4,12,37,44,45,47,49,52,74,76,114,115,118,119,134,165,191,192,194,195,196,197,198,205,245,249,250,254,361,366,406; UNIF boards: see unif_bmap.h (16 names).` | 源注释：随 P4 |
| 3 | `src/boards/mmc3_base_cart.h:19`（计划写 :24-34） | 注释 `24 MMC3-derived iNES mappers` 枚举漏 76 / 191 / 199（列表仅 24 个：12,37,44,45,47,49,52,74,114,115,116,118,119,165,192,194,195,198,205,245,249,250,254,406） | `MMC3 variant carts: 26 derived classes; the mmc3.cpp registry has 28 entries (incl. external Inits 116 / 199); mapper 76 is registered separately (kMapper76Register).` | 源注释：随 P4 |
| 4 | `src/boards/mmc3_variants_carts.h:36` | 注释称 `Names verified against src/boards/mmc3.cpp`，但 116 → `116.cpp:320` `UNLSL12_Init`、199 → `199.cpp:89` `Mapper199_Init`（仅注册条目在 `mmc3.cpp:1790/1829`） | `Names match the MapperEntryRegister table; two Init bodies live outside mmc3.cpp: 116 (116.cpp:320 UNLSL12_Init) and 199 (199.cpp:89 Mapper199_Init).` | 源注释：随 P4 |
| 5 | `src/boards/mmc3_cart.h:19-23` | 注释仍称 Strategy A 经 `Mapper4_Init` 安装的 `M4Power` 函数指针委托；实际 `Mmc3Cart::on_power()` 直调 `M4Power()`（`mmc3.cpp:1589-1595`，v1.15 B.1 已移除函数指针间接） | `on_power() calls M4Power() directly (no legacy function-pointer delegation); M4Power = GenMMC3Power + Karnov mirror hack.` | 源注释：随 P4 |
| 6 | `tests/tests.json:638` | 标题 `(169 mapper)`；实测表 175 条 / 去重 158 名 / 金标 152 个 | 标题改为 `mapper 状态字节 vs golden_mapper/*.bin (175 cases / 158 unique / 152 golden)` | `tests.json`：随 P6 |
| 7 | `AGENTS.md:40`（datalatch 行） | 写「15 用例 / 236 断言」；当前 `golden_mapper_latch_fingerprint.json` `_comment` 自证 40 cases，实测 `mapper_latch_golden_test` 输出 615 passed | 「**40 用例 / 615 断言**」 | `AGENTS.md`：随 P6 |
| 8 | `docs/history/plans/FCEUX11-addrlatch族-Rust全量移植-构建计划-2026-12-14.md:680` | 写 `mmc3.cpp`「1612 行」；实测总行 1866（`Get-Content .Count`），1612 为非空行数（`Measure-Object -Line` 口径） | `mmc3.cpp 1866 行（非空行 1612）` | 历史计划：随 P6（内容冻结，加注） |

### B.3 41 个 Init 逐板维度表

**图例 / 默认值**（来自 `GenMMC3_Init` / `GenMMC3Power` / `MMC3RegReset`：`mmc3.cpp:325-403,145-162`）：
- **写窗口默认**：$8000–$BFFF = `MMC3_CMDWrite`，$C000–$FFFF = `MMC3_IRQWrite`，$5000–$5FFF = `KT008HackWrite`；「写+」列只列板级额外/覆盖窗口。
- **读窗口默认**：$8000–$FFFF = `CartBR`；「读+」列只列额外/覆盖。
- `pwrap` / `cwrap` / `mwrap` 默认 = `GENPWRAP` / `GENCWRAP` / `GENMWRAP`；「—」= 默认。
- `reset` 默认 = `MMC3RegReset`；`power` 默认 = `GenMMC3Power`；「—」= 默认。
- **状态标签默认**：`KTEX`（`kt_extra` 1B）+ `MMC3_StateRegs`（`REGS` 8B · `CMD` · `A000` · `A001` · `IRQR` · `IRQC` · `IRQL` · `IRQA`，15B，顺序固定；连同 `KTEX` 共 16B）；`wram > 0` 时加 `WRAM`；「状态+」列只列额外标签（`EXPR(1–5)` = `AddExState(EXPREGS, len, 0, "EXPR")`；`CHRR` = 板级 CHR-RAM；`CMDI` = `cmdin` 1B；`PPUC` = `PPUCHRBus` 1B）。
- **isRevB**：默认 1（`static int isRevB = 1`，`mmc3.cpp:101`）；栏内 0 表示该 Init 置 0。
- **hook**：默认 `GameHBIRQHook = MMC3_hb`；`GenMMC3_Init` 按 `info->CRC32` 选择变体：`0x5104833e` / `0x5a6860f1` / `0xae280e20` → `MMC3_hb_KickMasterHack`；`0xfcd772eb` → `MMC3_hb_PALStarWarsHack`；其余 `MMC3_hb`（`mmc3.cpp:394-401`，适用所有经 `GenMMC3_Init` 的板）。`GameStateRestore = GenMMC3Restore`。
- **注册**：`✓` = `MapperEntryRegister`（均在 `mmc3.cpp:1739-1862`，`TKSROM_Init` 注册为 118）；`未注册(N)` = 在 `kUnregisteredBoardPowerMappers` 名单内；`UNIF` = 仅 `unif_bmap.h` 板名、未注册。
- **金标**：`✓` = `tests/fixtures/golden_mapper/<名>.bin` 存在（mmc3 为 `mmc3.bin`）；`—` = 缺。**byte-diff**：`名×n` = `mapper_byte_diff` 表行数；`—` = 无。

| # | Init（:行） | 板号 / UNIF | Init 参数 (prg,chr,wram,bat) | pwrap | cwrap | mwrap | 写+（额外/覆盖） | 读+ | reset | power | CHR-RAM | isRevB | 状态+ / hook | 注册 | 金标 | byte-diff |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | `Mapper4_Init` :441 | 4 | (512,256,`ws` 8 或 0, battery) | — | — | — | — | — | — | `M4Power` | — | 1 | 状态+WRAM（ws>0 时）；`hackm4=info->mirror` | ✓ | `mmc3.bin` 17B | mmc3×1 |
| 2 | `Mapper12_Init` :482 | 12 | (512,256,8,battery) | — | `M12CW` | — | — | $4100–$5FFF=`M12Read` | `M12Reset` | `M12Power` | — | **0** | `EXPR(2)` | ✓ | ✓ | mapper12×2 |
| 3 | `Mapper37_Init` :527 | 37 | (512,256,8,battery) | `M37PW` | `M37CW` | — | $6000–$7FFF=`M37Write` | — | `M37Reset` | `M37Power` | — | 1 | `EXPR(1)` | ✓ | ✓ | mapper37×1 |
| 4 | `Mapper44_Init` :568 | 44 | (512,256,8,battery) | `M44PW` | `M44CW` | — | $A000–$BFFF=`M44Write` | — | — | `M44Power` | — | 1 | `EXPR(1)` | ✓ | ✓ | mapper44×1 |
| 5 | `Mapper45_Init` :642 | 45 / UNIF SuperHIK8in1 | (512,256,8,battery) | `M45PW` | `M45CW` | — | $6000–$7FFF=`M45Write` | $5000–$5FFF=`M45Read` | `M45Reset` | `M45Power` | — | 1 | `EXPR(5)` | ✓ | ✓ | mapper45×1 |
| 6 | `Mapper47_Init` :679 | 47 | (512,256,8,**0**) | `M47PW` | `M47CW` | — | $6000–$7FFF=`M47Write` | — | — | `M47Power` | — | 1 | `EXPR(1)` | ✓ | ✓ | mapper47×1 |
| 7 | `Mapper49_Init` :725 | 49 | (512,256,0,0) | `M49PW` | `M49CW` | — | $6000–$7FFF=`M49Write` | $6000–$7FFF=null→`ANull` | `M49Reset` | `M49Power` | — | 1 | `EXPR(1)` | ✓ | ✓ | mapper49×1 |
| 8 | `Mapper52_Init` :770 | 52 | (256,256,8,battery) | `M52PW` | `M52CW` | — | $6000–$7FFF=`M52Write` | — | `M52Reset` | `M52Power` | — | 1 | `EXPR(2)` | ✓ | ✓ | mapper52×1 |
| 9 | `Mapper76_Init` :786 | 76 | (128,128,0,0) | — | `M76CW` | — | — | — | — | — | — | 1 | — | ✓（`:1859`） | ✓ | mapper76×1 |
| 10 | `Mapper74_Init` :800 | 74 | (512,256,8,battery) | — | `M74CW` | — | — | — | — | — | 2KB chip 0x10 | 1 | `CHRR` | ✓ | ✓ | mapper74×1 |
| 11 | `Mapper114_Init` :856 | 114 | (256,256,0,0) | `M114PWRAP` | — | — | $8000–$FFFF=`M114Write`（覆盖）；$5000–$7FFF=`M114ExWrite` | — | `M114Reset` | `M114Power` | — | **0** | `EXPR(1)`+`CMDI(1)` | ✓ | ✓ | mapper114×2 |
| 12 | `Mapper115_Init` :904 | 115 | (128,512,0,0) | `M115PW` | `M115CW` | — | $4100–$7FFF=`M115Write` | $5000–$5FFF=`M115Read` | — | `M115Power` | — | 1 | `EXPR(3)` | ✓ | ✓ | mapper115×2 |
| 13 | `Mapper119_Init` :937 | 119 | (512,64,0,0) | — | `TQWRAP` | — | — | — | — | — | 8KB chip 0x10 | 1 | `CHRR` | ✓ | ✓ | mapper119×2 |
| 14 | `Mapper134_Init` :974 | 134 | (256,256,0,0) | `M134PW` | `M134CW` | — | $6001=`M134Write` | — | `M134Reset` | `M134Power` | — | 1 | `EXPR(4)` | 未注册(134) | — | — |
| 15 | `Mapper165_Init` :1028 | 165 | (512,128,8,battery) | — | `M165CWM` | — | — | — | — | `M165Power` | 4KB chip 0x10 | 1 | `EXPR(4)`+`CHRR`+`PPU_hook=M165PPU` | ✓ | ✓ | mapper165×2 |
| 16 | `Mapper191_Init` :1047 | 191 | (256,256,8,battery) | — | `M191CW` | — | — | — | — | — | 2KB chip 0x10 | 1 | `CHRR` | ✓ | — | — |
| 17 | `Mapper192_Init` :1068 | 192 | (512,256,8,battery) | — | `M192CW` | — | — | — | — | — | 4KB chip 0x10 | 1 | `CHRR` | ✓ | ✓ | mapper192×2 |
| 18 | `Mapper194_Init` :1087 | 194 | (512,256,8,battery) | — | `M194CW` | — | — | — | — | — | 2KB chip 0x10 | 1 | `CHRR` | ✓ | ✓ | mapper194×2 |
| 19 | `Mapper195_Init` :1122 | 195 | (512,256,16,battery) | — | `M195CW` | — | $5000–$5FFF=CartBW（`M195Power`） | $5000–$5FFF=CartBR（`M195Power`） | — | `M195Power` | 4KB chip 0x10 | 1 | `CHRR` | ✓ | ✓ | mapper195×2 |
| 20 | `Mapper196_Init` :1169 | 196 | (128,128,0,0) | `M196PW` | — | — | $6000–$6FFF=`Mapper196WriteLo`；$8000–$FFFF=`Mapper196Write`（覆盖） | — | — | `Mapper196Power` | — | 1 | **无 EXPR ex-state**（EXPREGS 仅运行态） | 未注册(196) | — | — |
| 21 | `UNLMaliSB_Init` :1203 | UNIF MALISB | (128,128,0,0) | `UNLMaliSBPW` | `UNLMaliSBCW` | — | $8000–$FFFF=`UNLMaliSBWrite` | — | — | `UNLMaliSBPower` | — | 1 | — | UNIF | — | — |
| 22 | `Mapper197_Init` :1221 | 197 | (128,512,8,0) | — | `M197CW` | — | — | — | — | — | — | 1 | — | 未注册(197) | — | — |
| 23 | `Mapper198_Init` :1235 | 198 | (1024,0,16,battery) | `M198PW` | — | — | — | — | — | `M195Power` | — | 1 | — | ✓ | ✓ | mapper198×2 |
| 24 | `Mapper205_Init` :1287 | 205 / UNIF JC-016-2 | (256,128,0,0) | `M205PW` | `M205CW` | — | $6000–$7FFF=`M205Write` | — | `M205Reset` | `M205Power` | — | 1 | `EXPR(2)` | ✓ | ✓ | mapper205×2 |
| 25 | `GN45_Init` :1337 | 361 · 366 | (128,128,8,0) | `GN45PW` | `GN45CW` | — | $6000–$6FFF=`GN45Write0`；$7000–$7FFF=`GN45Write1` | — | `GN45Reset` | `GN45Power` | — | 1 | `EXPR(1)` | 未注册(361/366) | — | — |
| 26 | `Mapper245_Init` :1364 | 245 | (512,256,8,battery) | `M245PW` | `M245CW` | — | — | — | — | `M245Power` | — | 1 | `EXPR(1)` | ✓ | ✓ | mapper245×2 |
| 27 | `Mapper249_Init` :1404 | 249 | (512,256,8,battery) | `M249PW` | `M249CW` | — | $5000=`M249Write` | — | — | `M249Power` | — | 1 | `EXPR(1)` | ✓ | ✓ | mapper249×2 |
| 28 | `Mapper250_Init` :1428 | 250 | (512,256,8,battery) | — | — | — | $8000–$BFFF=`M250Write`；$C000–$FFFF=`M250IRQWrite`（覆盖） | — | — | `M250_Power` | — | 1 | — | ✓ | ✓ | mapper250×2 |
| 29 | `Mapper254_Init` :1456 | 254 | (128,128,8,battery) | — | — | — | $8000–$BFFF=`M254Write`（覆盖） | $6000–$7FFF=`MR254WRAM` | — | `M254_Power` | — | 1 | `EXPR(2)` | ✓ | ✓ | mapper254×2 |
| 30 | `Mapper406_Init` :1545 | 406 | (512,256,0,0) | — | — | — | $8000–$BFFF=`M406CMDWrite`；$C000–$FFFF=`M406IRQWrite`（覆盖） | — | — | `M406_Power` | — | 1 | — | ✓ | ✓ | mapper406×2 |
| 31 | `TBROM_Init` :1464 | UNIF TBROM | (64,64,0,0) | — | — | — | — | — | — | — | — | 1 | — | UNIF | — | — |
| 32 | `TEROM_Init` :1468 | UNIF TEROM | (32,32,0,0) | — | — | — | — | — | — | — | — | 1 | — | UNIF | — | — |
| 33 | `TFROM_Init` :1472 | UNIF TFROM / TR1ROM | (512,64,0,0) | — | — | — | — | — | — | — | — | 1 | — | UNIF | — | — |
| 34 | `TGROM_Init` :1476 | UNIF TGROM | (512,0,0,0) | — | — | — | — | — | — | — | — | 1 | — | UNIF | — | — |
| 35 | `TKROM_Init` :1480 | UNIF TKROM | (512,256,8,battery) | — | — | — | — | — | — | — | — | 1 | 状态+WRAM | UNIF | — | — |
| 36 | `TLROM_Init` :1484 | UNIF TLROM / TVROM | (512,256,0,0) | — | — | — | — | — | — | — | — | 1 | — | UNIF | — | — |
| 37 | `TSROM_Init` :1488 | UNIF TSROM | (512,256,8,0) | — | — | — | — | — | — | — | — | 1 | 状态+WRAM | UNIF | — | — |
| 38 | `TLSROM_Init` :1492 | UNIF TLSROM | (512,256,8,0) | — | `TKSWRAP` | `GENNOMWRAP` | — | — | — | — | — | 1 | 状态+WRAM+`PPUC`；`PPU_hook=TKSPPU` | UNIF | — | — |
| 39 | `TKSROM_Init` :1500 | 118 / UNIF TKSROM | (512,256,8,battery) | — | `TKSWRAP` | `GENNOMWRAP` | — | — | — | — | — | 1 | `PPUC`；`PPU_hook=TKSPPU` | ✓（118） | ✓ | mapper118×2 |
| 40 | `TQROM_Init` :1508 | UNIF TQROM | (512,64,0,0) | — | `TQWRAP` | — | — | — | — | — | 8KB chip 0x10 | 1 | `CHRR` | UNIF | — | — |
| 41 | `HKROM_Init` :1518 | UNIF HKROM | (512,512,1,battery) | — | — | — | — | — | — | — | — | 1 | 状态+WRAM（1KB：`WRAMSIZE==1024` 时 `GenMMC3Power` 装 $7000–$7FFF=`MAWRAMMMC6`/`MBWRAMMMC6`） | UNIF | — | — |

**表注**：
- Mapper4 的 `ws` 由 `info->CRC32` 决定：`0x93991433` / `0xaf65aa84`（Low-G-Man）→ `ws=0`，否则 8（`mmc3.cpp:442-448`）；`hackm4=info->mirror`。
- 19 号 `Mapper195_Init` 的 `M195Power` = `GenMMC3Power(); setprg4r(0x10,0x5000,2); SetWriteHandler(0x5000,0x5fff,CartBW); SetReadHandler(0x5000,0x5fff,CartBR)`；198 也走 `M195Power`。
- 20 号 `Mapper196_Init` 与 21 号 `UNLMaliSB_Init` 在 Init/Power 中写 `EXPREGS[0..1]`，但**没有** `AddExState(EXPREGS, …)`（无 `EXPR` 标签，parity 必须照抄）。
- 3 号 `M37Write` 等写窗口与默认处理器并存（$6000–$7FFF 不在默认三个窗口内，故不冲突）；11 号 M114 与 28/29/30 号是**覆盖**默认窗口（后装者生效）。
- 外部文件（不在 41 个 Init 内）：`116.cpp:320` `UNLSL12_Init`（注册于 `mmc3.cpp:1790`）、`199.cpp:89` `Mapper199_Init`（注册于 `mmc3.cpp:1829`）；其余 6 个已注册外部文件为 121 / 187 / 189 / 176 / 123 / 14。

### B.4 基线冻结（2026-12-17 实测）

| 项 | 读数 | 命令 / 说明 |
|---|---|---|
| 构建 | **EXIT=0** | VS 2026 DevShell（`Enter-VsDevShell -arch=x64`）+ `cmake --build build --config Release --parallel`（Ninja / Release / MSVC 14.52.37025；本次增量构建含重配置触发的重编译/重链接共 1109 步）。⚠️ 坑：未载入 DevShell 时 `cl` 报 `windows.h` 缺失（环境变量未注入，非代码问题） |
| 许可证头 | **EXIT=0**（scanned 676 / whitelisted 58 / OK） | `py scripts/license_headers/check.py`（本机 `python` 不在 PATH，改用 `py` 3.14.11） |
| `ctest -N` | 总 **68** / `-LE perf` **67** | 实际生成数（条件块已展开） |
| `ctest -LE perf` | **67 / 67 passed，0 failed，226.21 s，EXIT=0** | `ctest --test-dir build -C Release --output-on-failure -LE perf`（CI 同款） |
| cargo 依赖（CI 第一条） | **EXIT=0** | `cargo test --all-targets -p gba-core -p fceux11-core -p fceux11-formats -p fceux11-media -p fceux11-debug -p fceux11-utils -p fceux11-lua -p f11qa -p fceux11-rom-tests -p fceux11-mapper`；其中 `fceux11-mapper` 131 passed / 0 failed；`gba-core` 249 passed / 2 ignored |
| cargo 根 crate（CI 第二条） | **EXIT=0**：303 passed / 0 failed / 20 ignored | `cargo test -p fceux11-rust --no-default-features --features gba`（运行后 `git status` 不变，生成头未漂移） |
| `cargo test -p fceux11-mapper` | **131 passed / 0 failed / 0 ignored** | 独立复跑（6.57 s） |
| `mapper_byte_diff` | **Total 175 / Passed 169 / Skipped 6 / Failed 0 / PASS** | `f11qa_mapper_byte_diff_runner.exe`（`tests/` 下） |
| `mapper0_golden_test` | Passed **64** / Failed 0（8 用例） | 运行输出 |
| `mapper_latch_golden_test` | Passed **615** / Failed 0（40 用例） | fixture `_comment` 自证 + 运行输出 |
| `mapper_addrlatch_golden_test` | Passed **47** / Failed 0 | 运行输出（原「约 47」推导值实测确认） |
| `mapper_addrlatch_fingerprint_test` | Passed **219** / Failed 0 | 18 板 × 9 步 = 162 步 |
| blargg MMC3 冻结 | **12 条记录逐条核实（JSON）**；运行时**未复跑** | 本机 `tests/fixtures/blargg` 无 ROM（0/177）⇒ 无法复跑；manifest 18 条 / known_fail 12 条（含码与标志）已核（B.1）。运行时以 CI 拉取 ROM 后为准（诚实标注：本项本机仅核 JSON，未运行） |
| F11QA 4 条 | 冻结基线 4 键 = **true**；运行时**未复跑** | 本机 `tests/fixtures/_mirror_snapshot` 不存在、无 kgmqa-069/075 ROM；沿用冻结基线 + CI 镜像流程 |
| `bench_full_frame` | **46.105 ms**（60 帧中位数；warmup=3 / meas=7 / drop min+max） | `fceux11_bench_tolerance_test.exe --only=bench_full_frame`，`FCEUX11_BENCH_BASELINE=benchmarks/baseline_v1.10.json`；参考基线 v1.10 = 68.685 ms（本机更快；该次输出「baseline not enforced this run」⇒ advisory） |
| 金标体长 | `mmc3.bin` 文件 33B / 体 17B；其余 24 个 32B / 16B | 25 个（41 Init 口径，不含外部 116）；另 `mapper116.bin` 存在但属 116.cpp |
| fixture 计数 | `golden_mapper/*.bin` **152**；`tests/fixtures/mapper_*.nes` **196** | 目录实测 |

**25 个 MMC3 金标 SHA256**（`tests/fixtures/golden_mapper/`；按 41 Init 口径，不含外部 `mapper116.bin`）：

| 文件 | 体长 | SHA256 |
|---|---|---|
| mmc3.bin | 17 | `3b3c1a68786912dacabb9b50f9208f722bfa9880a6b94e9c262787ecd7cf826d` |
| mapper12.bin | 16 | `d4d4b5d091baf1b3bf46e04d0a77a265d047a69a12b431b3b1c98fb7d85ec187` |
| mapper37.bin | 16 | `2b8adc7fb51e19758413697deb23f642be2263fcf4ef537d458c6348da828344` |
| mapper44.bin | 16 | `d779aeb287048f3d42835ecbafa08f26025c1e0676a35a9233559683045312f9` |
| mapper45.bin | 16 | `dc613424bcff8560c7442c2cb1f264dd82da7502003d45a5d6e62e2f673c6de5` |
| mapper47.bin | 16 | `2c04730b260fe5cb101cc841d60e6991c8ec90788a6391ba4572caa452daa928` |
| mapper49.bin | 16 | `6c586218a0e0e98c285471fdf7c8000986d5136890f78cc19a5b2a5e7957a8cc` |
| mapper52.bin | 16 | `008e641c9beb0562f26d846cdcec2859806015300a1225bdb20c852e3bc21cae` |
| mapper74.bin | 16 | `46dff5bbdff167c68472d447030fb02d362c3dc814dca70aa3d2fa9b5580a6c2` |
| mapper76.bin | 16 | `2dbc559faea85ee88300edcc7d8e2f15829246e3d8fa30e0ff1f698a585135a8` |
| mapper114.bin | 16 | `8a5b0e6125368e25cd96023fa8cc3a0e0c6ee36e62e29e54939eff6eda8a8b23` |
| mapper115.bin | 16 | `38b468137cd1513f7203cc7b174d62f4635c48087315079ce31881fa2949b66f` |
| mapper118.bin | 16 | `2906282710e6618b4b1fa0b8916ff4f50752a08d8047f3b3127e2d778fd609e7` |
| mapper119.bin | 16 | `cda11014a5689f3302c760bd7f1410831e16ba92fe5be1633fbaef6ea9e6ed3d` |
| mapper165.bin | 16 | `4025fb1843d41d173e7bfcbd94cdd735cf9dff278e5b00c9f258cd2760cdf218` |
| mapper192.bin | 16 | `c33d4c31571b82715945b217589461a9cb7db289fe2301c331db76fb613d9152` |
| mapper194.bin | 16 | `9bc3f6c908ae251009abcfc1f064815b2cb33def3f2c98619a6e8abe127d21a8` |
| mapper195.bin | 16 | `964a512bad1043c8803b8e4dff9cd7ea61bca03c4ce8c46ea8b52d573de57d83` |
| mapper198.bin | 16 | `fce6e959b317996cc337c9332cba82c45875bde04c8995dcbf80041a544cafab` |
| mapper205.bin | 16 | `e8adf05ef2e4abbc9c9c0eb53f21526795105ba97a520c460585864a87187d7e` |
| mapper245.bin | 16 | `d2812a778d8c911012ad5031b586a7484ddf334ee1313a325c8d8431369d6faf` |
| mapper249.bin | 16 | `a8f543a82f03c08af20d9346a991dd77fc4e8bbb5efb4ff7ac7662a71471ad6b` |
| mapper250.bin | 16 | `0e81161a9335928deed660aadc1e60ac4702c351c6909322bed878eb06dada62` |
| mapper254.bin | 16 | `ef733dc5691312482d3cbaf15beb3dff53c8e8f06f602214fd0f8ebf333dea29` |
| mapper406.bin | 16 | `6376e715b6520a629883d338bcb67138aa2d13703417b7bdaf9b81a0cdbf3d05` |

（补充：外部 116 的 `mapper116.bin` = `e26833da4b8621e1d677e5acd5366a01f30ebe677b2396f18bff28d08a3a27a7`，16B 体；不计入本计划的 25 个。）

### B.5 op 需求表（MMC3 家族；证据坐标 = `src/boards/mmc3.cpp`）

| # | 需求（legacy 证据） | 需要的能力 | 状态 |
|---|---|---|---|
| 1 | 默认 PRG wrap `GENPWRAP`（:301-306） | `setprg8(A, (V & 0x7F) \| ((kt_extra & 4) << 4))` → op 1 `SetPrg8` | 已有（可用） |
| 2 | 默认 CHR wrap `GENCWRAP`（:297-299）· `M76CW` 的 `setchr2` / `M197CW` 的 `setchr2/setchr4` | op 5 `SetChr1` / op 6 `SetChr4` 已有；**op 17 `SetChr2` 缺** | **缺 17** |
| 3 | PRG 映射族 `setprg16/32/8r`（:818-819,871-874,1141,1230,1250-1252,1300 等） | op 3 `SetPrg16` / 4 `SetPrg32` / 2 `SetPrg8r` | 已有 |
| 4 | `setchr1r`（:795,1044,1063,1082,1100,1259） | **op 16 `SetChr1r`** | **缺 16** |
| 5 | `setchr4r`（:987） | **op 18 `SetChr4r`** | **缺 18** |
| 6 | `setchr2`（:783,1216,1218） | **op 17 `SetChr2`** | **缺 17** |
| 7 | `setprg4r`（:1117，`M195Power` / 198） | **op 19 `SetPrg4r`** | **缺 19** |
| 8 | IRQ 状态机 `ClockMMC3Counter`（:250-274）+ `X6502_IRQBegin/End(FCEU_IQEXT)`（:269,227,833；`FCEU_IQEXT=0x001`，`x6502.h:95`） | **op 20 `IrqBegin` / op 21 `IrqEnd`（aux=FCEU_IQEXT）** + Rust 持 IRQ 状态 | **缺 20/21**（r3=a 必需） |
| 9 | 扫描线回调 `GameHBIRQHook` 三变体（:276-290,394-401）· 读 `g_cpu.scanline()/scanline_ref()` | **新入口 `fceux11_mapper_event(ctx,kind,a,b,&plan)`**：kind 1 = HBlank（a=scanline,b=scanline_ref）；hook 变体 id 进 board profile | **缺**（r3=a 必需） |
| 10 | PPU 钩子 `TKSPPU`（:917-922；:1496,1504）· `M165PPU`（:1013-1021） | 同入口：kind 2 = PpuChrRead（a=A&0x1FFF） | **缺**（r3=a 必需） |
| 11 | `setmirror(...)`（:310,336,416,921,928） | op 8 `SetMirror`（op.a 原值直传；`MI_0=2`） | 已有（D2：kind 9/10 继续拒绝） |
| 12 | 装空读 handler `SetReadHandler(0x6000,0x7FFF,0)`（:722 → `ANull`） | **新 handler id 22 = `ANull`** | **缺 22** |
| 13 | 写/读窗口安装（默认 + 各板 + `M195Power`） | op 11 `InstallRead` / 12 `InstallWrite` + handler id 表 | 已有机制（需新 id：MMC3 CMD/IRQ 写、KT008、各板读写） |
| 14 | 写 WRAM 直写：`M45Write`（:604）`WRAM[A-0x6000]=V` · `M52Write`（:750）· `M205Write` → `CartBW(A,V)`（:1270）· `GN45Write0/1` → `CartBW(A,V)`（:1314,1323） | 需要「写 WRAM」能力：若 Rust 拥有 WRAM 缓冲可直写；`CartBW` 语义（按当前映射的 RAM 写）是否与直写等价须 P1 证明，否则需要写类 op | **P1 待定项**（P0 登记） |
| 15 | 状态共享（标签 15+ 个）：`MMC3_StateRegs` + `KTEX` + `EXPR(1–5)` + `CMDI` + `PPUC` + `CHRR` + `WRAM` | **通用 N 格 cells 表（上限 24）** + `AddExState(ptr,len,0,tag)` 注册；地址稳定 | **缺**（P1-b，Q4=a） |
| 16 | 进程级遗留量：`mmc3opts`（uint8，:80,374,382）· `isRevB`（static int，:101,485,857） | **进程级共享 cell**（跨 ctx 存活、不注册 ex-state、legacy 侧访问同一地址） | **缺**（P1-b，Q5=a） |
| 17 | 板级输入：`info->CRC32`（:394-401,444）· `UNIFchrrama`（:326,579,596,1349）· `PRGsize[1]` / `CHRsize[1]`（:1249,1258）· `GenMMC3_Init` 五参数 · 掩码改写（:369-371，D1=b 留 C++ Init） | **`MapperSpec` rev 5 扩字段**（crc32 / unif_chrram / split 标志 / 显式 prg·chr·wram·battery） | **缺**（P1-c） |
| 18 | 容量：power 计划 22–26 op | **`MAX_PLAN_OPS` 16 → 32**（`Plan` = 4 + 32×12 = 388B；生成头 / `static_assert` / Rust 布局锁同步） | **缺**（P1-a，Q3=a） |
| 19 | chip 分配与装新缓冲：`SetupCartPRGMapping`（:377）· `SetupCartCHRMapping`（:806,943,1036,1053,1074,1093,1129,1514 等）· `FCEU_MemoryRand` · `FCEU_CheatAddRAM` | 方案：Init 阶段留 C++（同现有桥）；`CheatRam` op 13 已有；`SetupChrMappingWritable`（15）不能装新缓冲 → 可选 kind 22/23 或继续留 C++ Init | 可留 C++ 侧 / 候选 kind 22–23 |
| 20 | 读 handler：`M12Read` / `M115Read` → `EXPREGS[2]` · `M45Read` 读开放总线 DB · `MR254WRAM` / `MAWRAMMMC6` 读 WRAM | 留 C++ 读 handler 表（handler id + Env；与 addrlatch 同法），依赖 #15 共享指针 | 已有机制（依赖 #15） |
| 21 | 写 handler 全表（`MMC3_CMDWrite`/`MMC3_IRQWrite`/`KT008HackWrite`/`M12Write`…`M406CMDWrite`，共 22 个函数） | `fceux11_mapper_write` 写入口已有（含 bus_value）；Rust 侧按板 sync 重构 | 已有入口（P2/P3 实现） |
| 22 | 生命周期：`GenMMC3_Init/Power/Close/RegReset/GenMMC3Restore` · 各板 Power / Reset · Cart on_power/on_reset/on_close | begin / power / reset / resync 入口已有；新增 MMC3 族 + 表驱动分派（P1-e） | 需接线（分派加性化） |
| 23 | hook 生命周期（`GameHBIRQHook` / `PPU_hook` / `GameStateRestore`） | 留 C++ 桥/Init，`on_close` 置空（`mmc3.cpp:1614` / `mmc3_base_cart.cpp:41-43` 既有模式） | 留 C++ 侧 |
| 24 | `SetupCartPRGMapping` / WRAM 分支 power：`if (mmc3opts & 1) { ... WRAMSIZE==1024 → MAWRAMMMC6/MBWRAMMMC6 ... setprg8r(0x10,0x6000,0) }`（:337-350） | op 2 `SetPrg8r` / op 13 `CheatRam` / InstallRead+Write 已有；`FCEU_MemoryRand` 留 C++ thunk（与现有桥一致） | 已有 + C++ thunk |

**D2 遗留复核**：`SetMirrorW`（kind 9）与 `SetNtaMem`（kind 10）在执行器 `mapper_rust_exec.cpp:162-168` 被直接拒绝并置共享失败标志；MMC3 无使用点（`setmirror(MI_0 + n)` 走 `SetMirror` 原值直传），保持拒绝 + 登记（§八 项 10）。

### B.6 手抄 op 级期望表（证据闸门）

> **逐条抄自 legacy** `src/boards/mmc3.cpp`（2026-12-17 读码），不派生自任何实现；P2/P3 的 Rust 锁以此为准。调整参数记作 `aux`（chip）/ `a` / `b`（与 `PlanOp` 字段同义）；调用顺序即 op 顺序。

#### B.6.1 `FixMMC3PRG(V)`（:117-127）

```c
void FixMMC3PRG(int V) {
    if (V & 0x40) {
        pwrap(0xC000, DRegBuf[6]);
        pwrap(0x8000, ~1);
    } else {
        pwrap(0x8000, DRegBuf[6]);
        pwrap(0xC000, ~1);
    }
    pwrap(0xA000, DRegBuf[7]);
    pwrap(0xE000, ~0);
}
```

默认 `pwrap = GENPWRAP`（:301-306）：`setprg8(A, (V & 0x7F) | ((kt_extra & 4) << 4))`。令 `extra = (kt_extra & 4) << 4`（bit2 置位时 = 0x40），`~1` 转 uint8 = 0xFE，`~0` 转 uint8 = 0xFF。**默认 op 期望（4 个，顺序固定）**：

- `V & 0x40` 时：`SetPrg8(0xC000, DRegBuf[6] & 0x7F | extra)` → `SetPrg8(0x8000, 0x7E | extra)`
- 否则：`SetPrg8(0x8000, DRegBuf[6] & 0x7F | extra)` → `SetPrg8(0xC000, 0x7E | extra)`
- `SetPrg8(0xA000, DRegBuf[7] & 0x7F | extra)`
- `SetPrg8(0xE000, 0x7F | extra)`

（`V` 为 int；`~1` / `~0` 在传入 `uint8 V` 形参时截断。板级 pwrap 替换见 B.6.7。）

#### B.6.2 `FixMMC3CHR(V)`（:129-143）

```c
void FixMMC3CHR(int V) {
    int cbase = (V & 0x80) << 5;
    cwrap((cbase ^ 0x000), DRegBuf[0] & (~1));
    cwrap((cbase ^ 0x400), DRegBuf[0] | 1);
    cwrap((cbase ^ 0x800), DRegBuf[1] & (~1));
    cwrap((cbase ^ 0xC00), DRegBuf[1] | 1);
    cwrap(cbase ^ 0x1000, DRegBuf[2]);
    cwrap(cbase ^ 0x1400, DRegBuf[3]);
    cwrap(cbase ^ 0x1800, DRegBuf[4]);
    cwrap(cbase ^ 0x1c00, DRegBuf[5]);
    if (mwrap) mwrap(A000B);
}
```

默认 `cwrap = GENCWRAP` → `setchr1(A, V)`；默认 `mwrap = GENMWRAP`（:308-311）→ `A000B = V; setmirror((V & 1) ^ 1)`；`GENNOMWRAP`（:313-315）→ `A000B = V`（无 op）。`cbase = (V & 0x80) << 5`（0 或 0x1000）。**默认 op 期望（顺序固定）**：

1. `SetChr1(cbase ^ 0x000, DRegBuf[0] & 0xFE)`
2. `SetChr1(cbase ^ 0x400, DRegBuf[0] | 0x01)`
3. `SetChr1(cbase ^ 0x800, DRegBuf[1] & 0xFE)`
4. `SetChr1(cbase ^ 0xC00, DRegBuf[1] | 0x01)`
5. `SetChr1(cbase ^ 0x1000, DRegBuf[2])`
6. `SetChr1(cbase ^ 0x1400, DRegBuf[3])`
7. `SetChr1(cbase ^ 0x1800, DRegBuf[4])`
8. `SetChr1(cbase ^ 0x1C00, DRegBuf[5])`
9. `mwrap(A000B)`：`GENMWRAP` → `SetMirror((A000B & 1) ^ 1)`；`GENNOMWRAP` → 0 op（仅改 `A000B`）

⚠️ 8 次 `cwrap` 是**逐次调用**；板级 cwrap 的自副作用（`M245CW` 重入 `FixMMC3PRG`、`M165CWM` 重算 FD/FE）每次都发生，见 B.6.7。

#### B.6.3 `MMC3_CMDWrite(A, V)`（:164-218）

```c
DECLFW(MMC3_CMDWrite) {
    switch (A & 0xE001) {
    case 0x8000:
        if ((V & 0x40) != (MMC3_cmd & 0x40)) FixMMC3PRG(V);
        if ((V & 0x80) != (MMC3_cmd & 0x80)) FixMMC3CHR(V);
        MMC3_cmd = V;
        break;
    case 0x8001: {
        int cbase = (MMC3_cmd & 0x80) << 5;
        DRegBuf[MMC3_cmd & 0x7] = V;
        switch (MMC3_cmd & 0x07) {
        case 0: cwrap((cbase ^ 0x000), V & (~1)); cwrap((cbase ^ 0x400), V | 1); break;
        case 1: cwrap((cbase ^ 0x800), V & (~1)); cwrap((cbase ^ 0xC00), V | 1); break;
        case 2: cwrap(cbase ^ 0x1000, V); break;
        case 3: cwrap(cbase ^ 0x1400, V); break;
        case 4: cwrap(cbase ^ 0x1800, V); break;
        case 5: cwrap(cbase ^ 0x1C00, V); break;
        case 6: if (MMC3_cmd & 0x40) pwrap(0xC000, V); else pwrap(0x8000, V); break;
        case 7: pwrap(0xA000, V); break;
        }
        break;
    }
    case 0xA000: if (mwrap) mwrap(V); break;
    case 0xA001: A001B = V; break;
    }
}
```

**默认 op 期望**：

- `A & 0xE001 == 0x8000`：条件触发 B.6.1 的 4 op（若 `(V&0x40)!=(MMC3_cmd&0x40)`）与 B.6.2 的 8+1 op（若 `(V&0x80)!=(MMC3_cmd&0x80)`），然后 `MMC3_cmd = V`（状态）。
- `A & 0xE001 == 0x8001`：先 `DRegBuf[MMC3_cmd & 7] = V`（状态），再按 `MMC3_cmd & 7`：

| `MMC3_cmd & 7` | 默认 cwrap / pwrap 展开（cbase = (MMC3_cmd & 0x80) << 5） |
|---|---|
| 0 | `SetChr1(cbase ^ 0x000, V & 0xFE)`、`SetChr1(cbase ^ 0x400, V \| 1)` |
| 1 | `SetChr1(cbase ^ 0x800, V & 0xFE)`、`SetChr1(cbase ^ 0xC00, V \| 1)` |
| 2 | `SetChr1(cbase ^ 0x1000, V)` |
| 3 | `SetChr1(cbase ^ 0x1400, V)` |
| 4 | `SetChr1(cbase ^ 0x1800, V)` |
| 5 | `SetChr1(cbase ^ 0x1C00, V)` |
| 6 | `MMC3_cmd & 0x40` ? `SetPrg8(0xC000, (V & 0x7F) \| extra)` : `SetPrg8(0x8000, (V & 0x7F) \| extra)` |
| 7 | `SetPrg8(0xA000, (V & 0x7F) \| extra)` |

- `A & 0xE001 == 0xA000`：默认 `mwrap` → `SetMirror((V & 1) ^ 1)`（`GENNOMWRAP` 时 0 op）。
- `A & 0xE001 == 0xA001`：`A001B = V`（仅状态）。
- 其余：无动作。

⚠️ 0x8000 分支先用 **V** 与**旧** `MMC3_cmd` 比较；FixMMC3CHR 内 mwrap 使用**当时的 A000B**；最后才更新 `MMC3_cmd`。

#### B.6.4 `MMC3_IRQWrite(A, V)`（:220-230）

```c
DECLFW(MMC3_IRQWrite) {
    switch (A & 0xE001) {
    case 0xC000: IRQLatch = V; break;
    case 0xC001: IRQReload = 1; break;
    case 0xE000: X6502_IRQEnd(FCEU_IQEXT); IRQa = 0; break;
    case 0xE001: IRQa = 1; break;
    }
}
```

op 期望：`0xC000` / `0xC001` / `0xE001` → 0 op（仅状态）；`0xE000` → `IrqEnd(aux = FCEU_IQEXT = 0x001)` + `IRQa = 0`；其余 0 op。

#### B.6.5 扫描线时钟与 IRQ 请求（:250-290）

```c
static void ClockMMC3Counter(void) {
    int count = IRQCount;
    ...
    if (!count || IRQReload) { IRQCount = IRQLatch; IRQReload = 0; }
    else IRQCount--;
    if ((count | isRevB) && !IRQCount) {
        if (IRQa) { X6502_IRQBegin(FCEU_IQEXT); }
    }
}
```

- **事件入口** `fceux11_mapper_event(ctx, 1 /*HBlank*/, a = scanline, b = scanline_ref, &plan)`：
  - 状态转移照原文（`count` 为**递减前**的旧值；`IRQCount` 为更新后的新值）。
  - 仅当 `(count_old | isRevB) != 0 && IRQCount_new == 0 && IRQa != 0` 时输出 1 个 `IrqBegin(aux = 0x001)`；否则 0 op。
- **hook 变体**（board profile 字段）：
  - normal `MMC3_hb`（:276-280）：每次事件 1 次 `ClockMMC3Counter()`。
  - `MMC3_hb_KickMasterHack`（:282-285）：`if (scanline_ref() == 238) Clock(); Clock();` → 238 线 2 次，其余 1 次。
  - `MMC3_hb_PALStarWarsHack`（:287-290）：`if (scanline_ref() == 240) Clock(); Clock();` → 240 线 2 次，其余 1 次。
- `isRevB`：进程级共享 cell（默认 1；`Mapper12_Init:485` / `Mapper114_Init:857` 置 0 且不恢复——parity-first 复刻）。
- 探针 `mmc3_probe_log`（:51-67，`FCEUX11_MMC3_PROBE=1`）只写 stderr，无 state / op 副作用。

#### B.6.6 PPU 事件（kind = 2，a = A & 0x1FFF）

- `TKSPPU`（:917-922）：`A &= 0x1FFF; A >>= 10; PPUCHRBus = A; setmirror(MI_0 + TKSMIR[A])`
  ⇒ 期望：`SetMirror(2 + TKSMIR[a >> 10])`；状态 `PPUCHRBus = a >> 10`。
- `M165PPU`（:1013-1021）+ `M165PPUFD/FE`（:992-1004）+ `M165CW`（:985-990）：
  - `(A & 0x1FF0) == 0x1FD0` → `EXPREGS[0] = 0xFD`；FD 体（若 `EXPREGS[0]==0xFD`）：`M165CW(0x0000, DRegBuf[0])`、`M165CW(0x1000, DRegBuf[2])`
  - `(A & 0x1FF0) == 0x1FE0` → `EXPREGS[0] = 0xFE`；FE 体（若 `==0xFE`）：`M165CW(0x0000, DRegBuf[1])`、`M165CW(0x1000, DRegBuf[4])`
  - `M165CW(x, V)`：`V == 0` → `SetChr4r(aux=0x10, a=x, b=0)`；否则 `SetChr4(a=x, b=V >> 2)`
  - 两分支外：0 op。

#### B.6.7 板级 wrap 原文 → op 映射

**pwrap**（默认 GENPWRAP = B.6.1）：

| 函数（:行） | 原文语义（逐字） | op 期望 |
|---|---|---|
| `M37PW` :494 | `if (EXPREGS[0] != 2) V &= 0x7; else V &= 0xF; V \|= EXPREGS[0] << 3; setprg8(A, V);` | `SetPrg8` |
| `M44PW` :538 | `NV = V; if (EXPREGS[0] >= 6) NV &= 0x1F; else NV &= 0x0F; NV \|= EXPREGS[0] << 4; setprg8(A, NV);` | `SetPrg8` |
| `M45PW` :593 | `MV = V & ((EXPREGS[3] & 0x3F) ^ 0x3F); MV \|= EXPREGS[1]; if (UNIFchrrama) MV \|= ((EXPREGS[2] & 0x40) << 2); setprg8(A, MV);` | `SetPrg8` |
| `M47PW` :653 | `V &= 0xF; V \|= EXPREGS[0] << 4; setprg8(A, V);` | `SetPrg8` |
| `M49PW` :689 | `if (EXPREGS[0] & 1) { V &= 0xF; V \|= (EXPREGS[0] & 0xC0) >> 2; setprg8(A, V); } else setprg32(0x8000, (EXPREGS[0] >> 4) & 3);` | `SetPrg8` 或 `SetPrg32` |
| `M52PW` :735 | `mask = 0x1F ^ ((EXPREGS[0] & 8) << 1); bank = ((EXPREGS[0] & 6) \| ((EXPREGS[0] >> 3) & EXPREGS[0] & 1)) << 4; setprg8(A, bank \| (V & mask));` | `SetPrg8` |
| `M114PWRAP` :815 | `if (EXPREGS[0] & 0x80) { setprg16(0x8000, EXPREGS[0] & 0xF); setprg16(0xC000, EXPREGS[0] & 0xF); } else setprg8(A, V & 0x3F);` | `SetPrg16` ×2 或 `SetPrg8` |
| `M115PW` :868 | `if (EXPREGS[0] & 0x80) { if (EXPREGS[0] & 0x20) setprg32(0x8000, (EXPREGS[0] & 0x0F) >> 1); else { setprg16(0x8000, EXPREGS[0] & 0x0F); setprg16(0xC000, EXPREGS[0] & 0x0F); } } else setprg8(A, V);` | `SetPrg32` / `SetPrg16`×2 / `SetPrg8` |
| `M134PW` :949 | `setprg8(A, (V & 0x1F) \| ((EXPREGS[0] & 2) << 4));` | `SetPrg8` |
| `M196PW` :1139 | `if (EXPREGS[0]) setprg32(0x8000, EXPREGS[1]); else setprg8(A, V);` | `SetPrg32` 或 `SetPrg8` |
| `UNLMaliSBPW` :1180 | `setprg8(A, (V & 3) \| ((V & 8) >> 1) \| ((V & 4) << 1));` | `SetPrg8` |
| `M198PW` :1228 | `if (V >= 0x50) setprg8(A, V & 0x4F); else setprg8(A, V);` | `SetPrg8` |
| `M205PW` :1247 | `bank = V & ((EXPREGS[0] & 2) ? 0x0F : 0x1F); if (PRGsize[1]) setprg8r((EXPREGS[0] & 3) ? (EXPREGS[0] - 1) : 0, A, bank); else setprg8(A, EXPREGS[0] << 4 \| bank);` | `SetPrg8r` 或 `SetPrg8` |
| `GN45PW` :1299 | `setprg8(A, (V & 0x0f) \| EXPREGS[0]);` | `SetPrg8` |
| `M245PW` :1355 | `setprg8(A, (V & 0x3F) \| ((EXPREGS[0] & 2) << 5));` | `SetPrg8` |
| `M249PW` :1374 | `if (EXPREGS[0] & 2) { if (V < 0x20) V = (V & 1) \| ((V >> 3) & 2) \| ((V >> 1) & 4) \| ((V << 2) & 8) \| ((V << 2) & 0x10); else { V -= 0x20; V = (V & 3) \| ((V >> 1) & 4) \| ((V >> 4) & 8) \| ((V >> 2) & 0x10) \| ((V << 3) & 0x20) \| ((V << 2) & 0xC0); } } setprg8(A, V);` | `SetPrg8` |

**cwrap**（默认 GENCWRAP → `SetChr1(A, V)`）：

| 函数（:行） | 原文语义（逐字） | op 期望 |
|---|---|---|
| `M12CW` :455 | `setchr1(A, (EXPREGS[(A & 0x1000) >> 12] << 8) + V);` | `SetChr1` |
| `M37CW` :503 | `NV = V; NV &= 0x7F; NV \|= EXPREGS[0] << 6; setchr1(A, NV);` | `SetChr1` |
| `M44CW` :546 | `NV = V; if (EXPREGS[0] < 6) NV &= 0x7F; NV \|= EXPREGS[0] << 7; setchr1(A, NV);` | `SetChr1` |
| `M45CW` :578 | `if (!UNIFchrrama) { NV = V; if (EXPREGS[2] & 8) NV &= (1 << ((EXPREGS[2] & 7) + 1)) - 1; else if (EXPREGS[2]) NV &= 0; NV \|= EXPREGS[0] \| ((EXPREGS[2] & 0xF0) << 4); setchr1(A, NV); } else setchr1(A, V);` | `SetChr1` |
| `M47CW` :659 | `NV = V & 0x7F \| EXPREGS[0] << 7; setchr1(A, NV);` | `SetChr1` |
| `M49CW` :698 | `NV = V & 0x7F \| (EXPREGS[0] & 0xC0) << 1; setchr1(A, NV);` | `SetChr1` |
| `M52CW` :741 | `mask = 0xFF ^ ((EXPREGS[0] & 0x40) << 1); bank = (((EXPREGS[0] >> 4) & 2) \| (EXPREGS[0] & 4) \| ((EXPREGS[0] >> 6) & (EXPREGS[0] >> 4) & 1)) << 7; setchr1(A, bank \| (V & mask));` | `SetChr1` |
| `M76CW` :781 | `if (A >= 0x1000) setchr2((A & 0xC00) << 1, V);` | `SetChr2`（A<0x1000 时 0 op） |
| `M74CW` :793 | `if ((V == 8) \|\| (V == 9)) setchr1r(0x10, A, V); else setchr1r(0, A, V);` | `SetChr1r` |
| `M115CW` :880 | `setchr1(A, (uint32)V \| ((EXPREGS[1] & 1) << 8));` | `SetChr1` |
| `TQWRAP` :933 | `setchr1r((V & 0x40) >> 2, A, V & 0x3F);` | `SetChr1r` |
| `M134CW` :953 | `setchr1(A, (V & 0xFF) \| ((EXPREGS[0] & 0x20) << 3));` | `SetChr1` |
| `M165CWM` :1006 | `if ((MMC3_cmd & 7) == 0 \|\| (MMC3_cmd & 7) == 2) M165PPUFD(); if ((MMC3_cmd & 7) == 1 \|\| (MMC3_cmd & 7) == 4) M165PPUFE();` | 每次调用按 B.6.6 展开 FD/FE（0 或 2 个 `SetChr4r/SetChr4` op） |
| `M165CW` :985 | `if (V == 0) setchr4r(0x10, A, 0); else setchr4(A, V >> 2);` | `SetChr4r` / `SetChr4` |
| `M191CW` :1043 | `setchr1r((V & 0x80) >> 3, A, V);` | `SetChr1r`（bank = V 全字节，注意含 bit7） |
| `M192CW` :1059 | `if (V==8\|\|V==9\|\|V==0xA\|\|V==0xB) setchr1r(0x10, A, V); else setchr1r(0, A, V);` | `SetChr1r` |
| `M194CW` :1080 | `if (V <= 1) setchr1r(0x10, A, V); else setchr1r(0, A, V);` | `SetChr1r` |
| `M195CW` :1098 | `if (V <= 3) setchr1r(0x10, A, V); else setchr1r(0, A, V);` | `SetChr1r` |
| `M197CW` :1212 | `if (A == 0x0000) setchr4(0x0000, V >> 1); else if (A == 0x1000) setchr2(0x1000, V); else if (A == 0x1400) setchr2(0x1800, V);` | `SetChr4` 或 `SetChr2`（其余 0 op） |
| `M205CW` :1256 | `bank = V & ((EXPREGS[0] & 2) ? 0x7F : 0xFF); if (CHRsize[1]) setchr1r((EXPREGS[0] & 3) ? (EXPREGS[0] - 1) : 0, A, bank); else setchr1(A, (EXPREGS[0] << 7) \| bank);` | `SetChr1r` 或 `SetChr1` |
| `GN45CW` :1303 | `setchr1(A, (V & 0x7F) \| (EXPREGS[0] << 3));` | `SetChr1` |
| `M245CW` :1348 | `if (!UNIFchrrama) setchr1(A, V & 7); EXPREGS[0] = V; FixMMC3PRG(MMC3_cmd);` | 条件 `SetChr1` + **每次调用重入 B.6.1 的 4 op**（FixMMC3CHR 的 8 次调用 ⇒ 4 op 出现 8 次、交错发生） |
| `M249CW` :1386 | `if (EXPREGS[0] & 2) V = (V & 3) \| ((V >> 1) & 4) \| ((V >> 4) & 8) \| ((V >> 2) & 0x10) \| ((V << 3) & 0x20) \| ((V << 2) & 0xC0); setchr1(A, V);` | `SetChr1` |
| `TKSWRAP` :924 | `TKSMIR[A >> 10] = V >> 7; setchr1(A, V & 0x7F); if (PPUCHRBus == (A >> 10)) setmirror(MI_0 + (V >> 7));` | `SetChr1(A, V & 0x7F)` + 条件 `SetMirror(2 + (V >> 7))` |

**mwrap**：`GENMWRAP`（:308）→ `A000B = V` 后 `SetMirror((V & 1) ^ 1)`；`GENNOMWRAP`（:313）→ `A000B = V`，0 op。

#### B.6.8 特殊写 handler / Power / Reset 对照（parity 要点）

| handler（:行） | 原文语义要点 |
|---|---|
| `KT008HackWrite` :233 | `(A & 3) == 0`：`kt_extra = (V == 0x27) ? 0 : V`；`FixMMC3PRG(MMC3_cmd)`；其余无动作 |
| `M12Write` :459 | `EXPREGS[0] = V & 1; EXPREGS[1] = (V & 0x10) >> 4;`（无 Fix、无 op） |
| `M37Write` :510 | `EXPREGS[0] = (V & 6) >> 1; FixMMC3PRG(MMC3_cmd); FixMMC3CHR(MMC3_cmd);` |
| `M44Write` :553 | `A & 1`：`EXPREGS[0] = V & 7; FixPRG; FixCHR`；否则 `MMC3_CMDWrite(A, V)` |
| `M45Write` :602 | `EXPREGS[3] & 0x40`：`WRAM[A - 0x6000] = V; return;`；否则 `EXPREGS[EXPREGS[4]] = V; EXPREGS[4] = (EXPREGS[4] + 1) & 3; FixPRG; FixCHR;` |
| `M49Write` :705 | 仅 `A001B & 0x80`：`EXPREGS[0] = V; FixPRG; FixCHR;` |
| `M52Write` :748 | `EXPREGS[1] != 0`：`WRAM[A - 0x6000] = V; return;`；否则 `EXPREGS[1] = V & 0x80; EXPREGS[0] = V; FixPRG; FixCHR;` |
| `M114Write` :826 | `A&0xE001`：0x8001→`CMDWrite(0xA000,V)`；0xA000→`CMDWrite(0x8000, (V&0xC0) \| m114_perm[V&7]); cmdin = 1`；0xC000→`if (!cmdin) break; CMDWrite(0x8001,V); cmdin = 0`；0xA001→`IRQLatch=V`；0xC001→`IRQReload=1`；0xE000→`IrqEnd + IRQa=0`；0xE001→`IRQa=1` |
| `M114ExWrite` :838 | `A <= 0x7FFF`：`EXPREGS[0] = V; FixPRG;` |
| `M115Write` :884 | `A==0x5080→EXPREGS[2]=V`；`A==0x6000→EXPREGS[0]=V`；`A==0x6001→EXPREGS[1]=V`；然后总是 `FixPRG` |
| `M134Write` :957 | `EXPREGS[0] = V; FixMMC3CHR; FixMMC3PRG;`（顺序与多数板相反） |
| `Mapper196Write` :1146 | `A >= 0xC000`：地址重排 `(A&0xFFFE) \| ((A>>2)&1) \| ((A>>3)&1)` → `IRQWrite`；否则 `(A&0xFFFE) \| ((A>>2)&1) \| ((A>>3)&1) \| ((A>>1)&1)` → `CMDWrite` |
| `Mapper196WriteLo` :1156 | `EXPREGS[0] = 1; EXPREGS[1] = (V & 0xf) \| (V >> 4); FixPRG;` |
| `UNLMaliSBWrite` :1188 | `A >= 0xC000`：`(A&0xFFFE)\|((A>>2)&1)\|((A>>3)&1)` → `IRQWrite`；否则 `(A&0xFFFE)\|((A>>3)&1)` → `CMDWrite` |
| `M205Write` :1265 | `EXPREGS[0] = V & 3; if (V & 1) EXPREGS[0] \|= EXPREGS[1]; CartBW(A, V); FixPRG; FixCHR;` |
| `GN45Write0` :1307 | `EXPREGS[2] == 0`：`EXPREGS[0] = A & 0x30; EXPREGS[2] = A & 0x80; FixPRG; FixCHR;`；否则 `CartBW(A, V)` |
| `GN45Write1` :1317 | `EXPREGS[2] == 0`：`EXPREGS[0] = V & 0x30; FixPRG; FixCHR;`；否则 `CartBW(A, V)` |
| `M249Write` :1392 | `EXPREGS[0] = V; FixPRG; FixCHR;` |
| `M250Write` :1414 | `MMC3_CMDWrite((A & 0xE000) \| ((A & 0x400) >> 10), A & 0xFF)` —— 写值取**地址低字节**（legacy 原样） |
| `M250IRQWrite` :1418 | `MMC3_IRQWrite((A & 0xE000) \| ((A & 0x400) >> 10), A & 0xFF)` |
| `M254Write` :1442 | `A==0x8000→EXPREGS[0]=0xff`；`A==0xA001→EXPREGS[1]=V`；然后总是 `MMC3_CMDWrite(A, V)` |
| `M406CMDWrite` :1526 | `MMC3_CMDWrite((A & 0xFFFE) \| ((A & 2) >> 1), V)` |
| `M406IRQWrite` :1530 | `MMC3_IRQWrite((A & 0xFFFE) \| ((A & 2) >> 1), V)` |

**Power / Reset（逐字要点；其余板无覆盖 = 默认 GenMMC3Power / MMC3RegReset）**：

| 板 | 原文 |
|---|---|
| 4 | `M4Power` :413：`GenMMC3Power(); A000B = (hackm4 ^ 1) & 1; setmirror(hackm4);`（`hackm4 = info->mirror`，:450） |
| 12 | `M12Power` :468：`EXPREGS[0]=EXPREGS[1]=0; EXPREGS[2]=1; GenMMC3Power(); SetWriteHandler(0x4100,0x5FFF,M12Write); SetReadHandler(0x4100,0x5FFF,M12Read);`；`M12Reset` :476：`EXPREGS[0]=EXPREGS[1]=0; EXPREGS[2]^=1; MMC3RegReset();` |
| 37 | `M37Power` :521：`EXPREGS[0]=0; GenMMC3Power(); SetWriteHandler(0x6000,0x7FFF,M37Write);`；`M37Reset` :516：`EXPREGS[0]=0; MMC3RegReset();` |
| 44 | `M44Power` :562：`EXPREGS[0]=0; GenMMC3Power(); SetWriteHandler(0xA000,0xBFFF,M44Write);` |
| 45 | `M45Power` :628：`GenMMC3Power(); EXPREGS[0..5]=0; SetWriteHandler(0x6000,0x7FFF,M45Write); SetReadHandler(0x5000,0x5FFF,M45Read);`（写窗口 v2.0.5 A4 已收窄到 $6000–$7FFF）；`M45Reset` :621：`EXPREGS[0..4]=0; EXPREGS[5]++; EXPREGS[5]&=7; MMC3RegReset();` |
| 47 | `M47Power` :672：`EXPREGS[0]=0; GenMMC3Power(); SetWriteHandler(0x6000,0x7FFF,M47Write);` |
| 49 | `M49Power` :718：`M49Reset(); GenMMC3Power(); SetWriteHandler(0x6000,0x7FFF,M49Write); SetReadHandler(0x6000,0x7FFF,0);`；`M49Reset` :713：`EXPREGS[0]=0; MMC3RegReset();` |
| 52 | `M52Power` :764：`M52Reset(); GenMMC3Power(); SetWriteHandler(0x6000,0x7FFF,M52Write);`；`M52Reset` :759：`EXPREGS[0]=EXPREGS[1]=0; MMC3RegReset();` |
| 114 | `M114Power` :845：`GenMMC3Power(); SetWriteHandler(0x8000,0xFFFF,M114Write); SetWriteHandler(0x5000,0x7FFF,M114ExWrite);`；`M114Reset` :851：`EXPREGS[0]=0; MMC3RegReset();` |
| 115 | `M115Power` :898：`GenMMC3Power(); SetWriteHandler(0x4100,0x7FFF,M115Write); SetReadHandler(0x5000,0x5FFF,M115Read);` |
| 134 | `M134Power` :963：`EXPREGS[0]=0; GenMMC3Power(); SetWriteHandler(0x6001,0x6001,M134Write);`；`M134Reset` :969：`EXPREGS[0]=0; MMC3RegReset();` |
| 165 | `M165Power` :1023：`EXPREGS[0]=0xFD; GenMMC3Power();`（Init 装 `PPU_hook=M165PPU`） |
| 195 / 198 | `M195Power` :1115：`GenMMC3Power(); setprg4r(0x10,0x5000,2); SetWriteHandler(0x5000,0x5fff,CartBW); SetReadHandler(0x5000,0x5fff,CartBR);` |
| 196 | `Mapper196Power` :1162：`GenMMC3Power(); EXPREGS[0]=EXPREGS[1]=0; SetWriteHandler(0x6000,0x6FFF,Mapper196WriteLo); SetWriteHandler(0x8000,0xFFFF,Mapper196Write);` |
| UNLMaliSB | `UNLMaliSBPower` :1198：`GenMMC3Power(); SetWriteHandler(0x8000,0xFFFF,UNLMaliSBWrite);` |
| 205 | `M205Power` :1281：`EXPREGS[0]=EXPREGS[1]=0; GenMMC3Power(); SetWriteHandler(0x6000,0x7FFF,M205Write);`；`M205Reset` :1275：`EXPREGS[0]=0; EXPREGS[1]^=2; MMC3RegReset();` |
| GN45 | `GN45Power` :1331：`GenMMC3Power(); SetWriteHandler(0x6000,0x6fff,GN45Write0); SetWriteHandler(0x7000,0x7fff,GN45Write1);`；`GN45Reset` :1326：`EXPREGS[0]=EXPREGS[2]=0; MMC3RegReset();` |
| 245 | `M245Power` :1359：`EXPREGS[0]=0; GenMMC3Power();` |
| 249 | `M249Power` :1398：`EXPREGS[0]=0; GenMMC3Power(); SetWriteHandler(0x5000,0x5000,M249Write);` |
| 250 | `M250_Power` :1422：`GenMMC3Power(); SetWriteHandler(0x8000,0xBFFF,M250Write); SetWriteHandler(0xC000,0xFFFF,M250IRQWrite);` |
| 254 | `M254_Power` :1450：`GenMMC3Power(); SetWriteHandler(0x8000,0xBFFF,M254Write); SetReadHandler(0x6000,0x7FFF,MR254WRAM);` |
| 406 | `M406_Power` :1538：`GenMMC3Power(); SetWriteHandler(0x8000,0xBFFF,M406CMDWrite); SetWriteHandler(0xC000,0xFFFF,M406IRQWrite);` |
| TLSROM / TKSROM | Init 装 `cwrap=TKSWRAP`、`mwrap=GENNOMWRAP`、`PPU_hook=TKSPPU`；无 Power/Reset 覆盖 |

**GenMMC3Power（:325-354）原文**：

```c
void GenMMC3Power(void) {
    if (UNIFchrrama) setchr8(0);
    SetWriteHandler(0x8000, 0xBFFF, MMC3_CMDWrite);
    SetWriteHandler(0xC000, 0xFFFF, MMC3_IRQWrite);
    SetReadHandler(0x8000, 0xFFFF, CartBR);
    SetWriteHandler(0x5000,0x5FFF, KT008HackWrite);
    A001B = A000B = 0;
    setmirror(1);
    if (mmc3opts & 1) {
        if (WRAMSIZE == 1024) {
            FCEU_CheatAddRAM(1, 0x7000, WRAM);
            SetReadHandler(0x7000, 0x7FFF, MAWRAMMMC6);
            SetWriteHandler(0x7000, 0x7FFF, MBWRAMMMC6);
        } else {
            FCEU_CheatAddRAM(WRAMSIZE >> 10, 0x6000, WRAM);
            SetWriteHandler(0x6000, 0x6000 + ((WRAMSIZE - 1) & 0x1fff), CartBW);
            SetReadHandler(0x6000, 0x6000 + ((WRAMSIZE - 1) & 0x1fff), CartBR);
            setprg8r(0x10, 0x6000, 0);
        }
        if (!(mmc3opts & 2))
            FCEU_MemoryRand(WRAM, WRAMSIZE, true);
    }
    MMC3RegReset();
    if (CHRRAM)
        FCEU_MemoryRand(CHRRAM, CHRRAMSIZE, true);
}
```

power op 期望（顺序）：（若 `UNIFchrrama`）`SetChr8(0)` → `InstallWrite(0x8000,0xBFFF,CMD)` → `InstallWrite(0xC000,0xFFFF,IRQ)` → `InstallRead(0x8000,0xFFFF,CartBR)` → `InstallWrite(0x5000,0x5FFF,KT008)` → `SetMirror(1)` →（若 `mmc3opts & 1`）`CheatRam(...)` / 两条 handler / `SetPrg8r(0x10,0x6000,0)`（1024 分支额外装 MAWRAMMMC6/MBWRAMMMC6 于 $7000–$7FFF；非 1024 分支装 CartBW/CartBR 于 $6000..）→ `MMC3RegReset()` 的 op（FixPRG 4 + FixCHR 8 + mwrap→SetMirror：`A000B=0` ⇒ `SetMirror(1)`）。（`FCEU_MemoryRand` 留 C++ thunk；`FCEU_CheatAddRAM` = op 13。）

**GenMMC3_Init（:362-403）要点**：默认三 wrap = GENPWRAP / GENCWRAP / GENMWRAP；`WRAMSIZE = wram << 10`；掩码改写 `PRGmask8[0] &= (prg>>13)-1`、`CHRmask1[0] &= (chr>>10)-1`、`CHRmask2[0] &= (chr>>11)-1`（D1=b 留 C++ Init）；`wram` 非 0 ⇒ `mmc3opts |= 1` + 分配 WRAM + `SetupCartPRGMapping(0x10, WRAM, WRAMSIZE, 1)` + `AddExState(WRAM, WRAMSIZE, 0, "WRAM")`；`battery` 非 0 ⇒ `mmc3opts |= 2` + `addSaveGameBuf(WRAM, WRAMSIZE)`；`AddExState(&kt_extra, 1, 0, "KTEX")`；`AddExState(MMC3_StateRegs, ~0, 0, 0)`；`info->Power = GenMMC3Power; info->Reset = MMC3RegReset; info->Close = GenMMC3Close`；CRC32 选 hook（四值见 B.3）；`GameStateRestore = GenMMC3Restore`（`FixPRG(MMC3_cmd); FixCHR(MMC3_cmd)`）。

**存档 / 快照（G8 依据）**：`Mmc3Cart::save_mapper_state()`（:1623-1637）= 17 字节：`DRegBuf[8]` → `MMC3_cmd` → `A000B` → `A001B` → `IRQReload` → `IRQCount` → `IRQLatch` → `IRQa` → `mmc3opts` → `kt_extra`；其余板用 `MapperStrategyA` 16 字节默认体（state.rs 4 个 LE u32：mapper_number / mirror / wram_size / battery）。ExState 标签注册顺序 = 各 Init 的 `AddExState` 调用顺序（GenMMC3_Init 先 `WRAM` → `KTEX` → `MMC3_StateRegs`；板级再追加 `EXPR` / `CMDI` / `CHRR` / `PPUC`，如 114 为 EXPR→CMDI、165 为 CHRR→EXPR）。

**Cart 生命周期覆盖（P4 的 C++ 桥须照抄的直接调用）**：`on_power` 覆盖 18 个已注册板（12 37 44 45 47 49 52 114 115 116 165 195 205 245 249 250 254 406，`mmc3.cpp:1683-1700`；另有 198→`M195Power`、199→`M199Power`、4→`M4Power`）；`on_reset` 覆盖 7 个（12 37 45 49 52 114 205，:1728-1734）；`on_close` 置空 `GameHBIRQHook`（:1614）。其余板走基类 `GenMMC3Power` / `MMC3RegReset`。

### B.7 §A.5 未确认项逐条确认（P0 必须；全部关闭）

| # | 原未确认项 | P0 确认结果（证据） |
|---|---|---|
| 1 | `CartInfo_PowerForward` / `ResetForward` 覆盖机制未在 `ines.cpp` 验证 | **已证实**：`cart.cpp:69-77` 定义（经 `currCartInfo->cart_obj->on_power()/on_reset()`）；`ines.cpp:101-102` 与 `unif.cpp:106-107` 在生产 cart 对象时覆写 `iNESCart/UNIFCart.Power/Reset`；`cart.h:129-130` 是 `CartInfo::clear()` 的默认值。⇒ 注册板的板级 `info->Power/Reset` 赋值被转发顶掉；未注册板保留原指针。 |
| 2 | `mmc3opts` / `isRevB` 跨载入泄漏运行时影响未测 | **静态机制确认**：`mmc3opts`（uint8=0，:80）只在 `GenMMC3_Init` `:374` `\|=1` / `:382` `\|=2`，全文件无清零；`isRevB`（static int=1，:101）仅 `Mapper12_Init:485` / `Mapper114_Init:857` 置 0，无恢复。**运行时影响仍未测**：不在 P0 写实现代码的范围内，登记为 P1-b / G12「同进程二次装载」锁项（Q5=a 进程级共享 cell）。 |
| 3 | `SetReadHandler(...,0)` → `ANull` 返回值语义未读 | **已读**：`SetReadHandler` 在 `func == nullptr` 时改为 `ANull`（`fceu.cpp:300-304`）；`ANull` 返回 `g_cpu.native_layout().DB`（开放总线，`fceu.cpp:266-268`），无其他副作用。⇒ 新 handler id 22 语义 = 返回 DB。 |
| 4 | `addr_latch_read_handler`（原引 :224-241）是否有外部调用方 | **已核**：仅 `mapper_addrlatch_rust.cpp:183-200` 定义 + `mapper_addrlatch_rust.h:66` 声明；全 `src` grep 零调用方。坐标更正为 :183-200；P1-e 可安全删除（并顺带消除 `kReads` 表的重复开关）。 |
| 5 | UNIF 板（`TBROM`…`HKROM` / `UNLMaliSB`）的装载入口未读 | **已读**：`unif.cpp:22` 注释指明 `unif_bmap.h` 的 `BMAPPING bmap[]`；`unif.cpp:43` `UNIFBoardInit()`；`UNIFLoad` `:88-100` 经 `find_mapper_by_init()` 解析，未注册板保持板级 `Power/Reset`（R22 修复形态），UNIF-only 板注册须用 sentinel 号（`:93-96`）。⇒ P3 经 `UnifMapperEntryRegister` 注册后，`find_mapper(sentinel)` 仍为 null 的约束成立。 |
| 6 | 三套状态布局与金标体长的对应未运行验证 | **已核**：`Mmc3Cart::save_mapper_state()`（:1623-1637）= 17B（B.6 末节列出字段）；其余板 `MapperStrategyA` 16B 默认体；金标文件实测 = 16B 头 + 17B/16B 体（33B/32B）；`mapper_byte_diff` 运行 169 pass 证明体内容与金标逐字节一致（含 mmc3 120 帧案）。 |
| 7 | `add_test` 68 / `-LE perf` 67 文本统计，实际生成数待构建确认 | **已实测**：`ctest -N` = **Total Tests: 68**；`ctest -N -LE perf` = **Total Tests: 67**（条件块已全部展开）。与文本一致。 |
| 8 | 断言数 615 为 JSON 自证；addrlatch 约 47 为推导值 | **已实测运行输出**：`mapper_latch_golden_test` Passed **615** / Failed 0（与 fixture `_comment`「40 cases」一致）；`mapper_addrlatch_golden_test` Passed **47** / Failed 0（推导值确认）；`mapper0_golden_test` 64；`mapper_addrlatch_fingerprint_test` **219 断言**（18 板 × 9 步 = 162 步，步数与断言数分列）。 |
| 9 | `mmc3.cpp` Init 计数 41 vs 42 的差未定位 | **已定位**：`*_Init(CartInfo*)` 定义 = **41**（不含 `GenMMC3_Init`）；含 `GenMMC3_Init` 的唯一函数名 = **42**；文本命中 43 行 = 41 定义 + `GenMMC3_Init` 前向声明（:111）+ `GenMMC3_Init` 定义（:362）。无其他 Init。 |
| 10 | sachen 家族金标与 byte-diff 覆盖未核 | **快查（不改动、不排期）**：`sachen.cpp` 15 个 Init（S74LS374N/NA、S8259A-D、SA0161M、SA72007、SA72008、SA009、SA0036、SA0037、TCU01、TCU02、TCA01）；iNES 映射 8 号（113/136/137/138/139/141/143/147）+ 15 个 UNIF 板名；金标 7/8（缺 `mapper113.bin`）；byte-diff 7/8（无 mapper113）。 |

### B.8 出口自检与未验证项

- **git diff 范围**：`git status --short` 仅本文件（`docs/plans/FCEUX11-mmc3族-Rust迁移与框架扩容-构建计划-2026-12-17.md`）；**未写任何实现代码；版本号未动；未 push / 未 tag / 未发版**。✔ 满足 P0 出口「`git diff` 只含 `docs/plans/`；未写任何实现代码；基线读数入档」。
- **P0 清单对照**：① 复核 §一 读数 → B.1/B.7；② 冻结基线 → B.4；③ 订正 §1.9 八条文档偏差 → B.2（受 P0 出口约束：**权威订正文本入档，源文件注释 / tests.json / AGENTS.md / 历史计划的落地随 P4/P6**）；④ 41 Init 逐板维度表 → B.3；⑤ op 需求表 + 手抄 op 级期望表 → B.5/B.6；⑥ Q1–Q7 业主裁决 → r2–r4（§2.9，全部已决）。
- **复核结论**：§一 的读数除 §B.2 的 8 条文档偏差与 3 处坐标微差（§1.6 重复开关 :183-200、§1.4 kind 9/10 :162-168、§1.7 cart_class :150 起）外**全部属实**；P1 可按原计划开工。
- **本机未验证项（诚实登记，不阻塞 P0 出口）**：
  1. **blargg 12 条冻结失败**：仅核 JSON 记录与 manifest 18 条；本机 `tests/fixtures/blargg` 无 ROM（0/177），未运行时复跑（CI 拉取 ROM 后由 `f11qa_blargg_runner` 复跑）。
  2. **F11QA 4 条 kgmqa**：冻结基线 4 键全 true、`tests.json` 条目已核；本机无 `tests/fixtures/_mirror_snapshot` 与对应 ROM，未复跑矩阵（CI 镜像流程）。
  3. **`mmc3opts` / `isRevB` 跨载入泄漏的运行时影响**：静态机制已确认（B.7-2）；运行时锁在 P1-b / G12 的「同进程二次装载」用例。
  4. **§1.10 其他家族对照表**：未复测（仅 sachen 覆盖快查，A.5-10）。
  5. **`mapper_byte_diff` 6 个 skip 明细**：未逐条展开（Summary 169/6/0 与计划读数一致）。
- **基线复现提示**：构建必须载入 VS DevShell（否则 `windows.h` 缺失）；本机完整构建 + LTCG 链接可能超过单次 20 分钟工具上限，需续跑增量构建；`ctest -LE perf` 约 226 s；两条 cargo 命令须在 `src/rust` 下运行（第一条 `--all-targets`，第二条根 crate `--no-default-features --features gba`）。

## 十二、附录 C · P1 执行记录（2026-12-17 实测）

> **P1 = 框架扩容（ABI rev 4 → 5），不迁板。** 未动版本号；未 push / 未 tag / 未发版（改动在工作树，待业主裁决提交）。
> 基线：P0 冻结读数（附录 B）。本轮新增 1 个 ctest 项（68/68），原 67 项逐字零回归。

### C.1 改动面

| 面 | 文件 | 内容 |
|---|---|---|
| Rust 框架 | `plan.rs` · `core/mod.rs` · `lib.rs` · `ffi.rs` | 容量 32 · op 16–21 · handler 22 · MapperSpec 52B · MapperInit 64B + cells · ABI 5 · trait 分派 · event / process_cell 符号 |
| Rust 新模块 | `dispatch.rs` · `events.rs` · `state_cells.rs` | 表驱动 family 分派（trait + Family 表）· 事件/变体常量 · N 格 cells + 进程级 cell |
| C++ 执行器 | `src/mapper_rust_exec.cpp` | op 16–21 实装 · handler 22 → `SetReadHandler(..., nullptr)`（`ANull`）· 新 static_asserts（常量 / 容量 32 / Plan 388B）· kind 9/10 仍拒绝 |
| C++ 共享桥 | `src/mapper_rust_bridge.{h,cpp}`（新） | ABI 布局锁（MapperCell/MapperSpec/MapperInit）· `BridgeState` / `make_spec` / `release` / `create_context` / `make_env` · `apply_begin/power/reset/resync` · snapshot 包装 · `register_cells` · `HookHolder` |
| C++ 三桥 | `mapper0_rust.cpp` · `mapper_latch_rust.cpp` · `mapper_addrlatch_rust.cpp`（重写） | 只保留家族特有部分；`addr_latch_read_handler` 改为扫描同一 `kReads` 表（无 `switch (id)`）；三桥均 include 共享模板 |
| 构建 | `src/CMakeLists.txt` · `tests/CMakeLists.txt` | 新源文件入 SRC_CORE；新 ctest 目标 `fceux11_mapper_p1_framework_test` |
| 测试 | `tests/f11qa/boards/mapper_p1_framework_test.cpp`（新，58 断言）；`mapper_reset_phase_test.cpp`（probe 4→5） | P1 能力锁；既有 ABI 版本断言同步 |
| 生成头 | `src/rust/fceux11_rust.h`（构建产物，不入 git） | 由根 crate `build.rs` 重生成：新结构/符号/常量 |

### C.2 各子阶段落地

- **P1-a**：`MAX_PLAN_OPS = 32`（`Plan` = 4 + 32×12 = **388B**）；`OpKind` 16 `SetChr1r` / 17 `SetChr2` / 18 `SetChr4r` / 19 `SetPrg4r` / 20 `IrqBegin` / 21 `IrqEnd`；handler id **22 = `ANull`**（执行器特判：`SetReadHandler(a,b,nullptr)`，源码实证 `ANull` 返回开放总线 `DB`，`fceu.cpp:266-268,300-304`）；kind 9 `SetMirrorW` / 10 `SetNtaMem` 维持拒绝（D2）。op 22/23（`SetupPrgMapping`/`SetupChrMapping`）按 R6 未实现（无板使用）。
- **P1-b**：`MapperCell { ptr, len, _pad, tag }` 24B（tag = `const char *`）；`StateCells` 上限 `MAX_CELLS = 24`，每格独立 `Box<[u8]>` 堆缓冲（扩容不移动数据）、`build_ffi()` 保持插入顺序；`MapperInit` 追加 `cells`（偏移 48）与 `cell_count`（偏移 56），总长 48 → **64B**；进程级 cell：`mmc3opts`（id 0，1B，初值 0）、`isRevB`（id 1，4B，初值 1），经新符号 `fceux11_mapper_process_cell(id, out_len)` 暴露，跨 ctx 存活、不随 close 释放、**不在** cells 表 / 不注册 ex-state；`latche` / `dipswitch` 原字段保留（三族 ABI 零回归）；C++ `mapper_bridge::register_cells(const MapperInit&)` 按数组顺序调用 `AddExState(ptr,len,0,tag)`，空/零长度跳过，`cell_count > MAX_CELLS` 置共享失败标志。
- **P1-c**：`MapperSpec` 32 → **52B**（align 4）：新增 `crc32`@32 · `prg_kb`@36 · `chr_kb`@40 · `wram_kb`@44 · `unif_chrram`@48 · `split_prg_chip`@49 · `split_chr_chip`@50 · `_pad2`@51；既有字段偏移不变；Rust `#[test]` 与 C++ `static_assert` 双锁。掩码改写按 D1=b 留在 C++ Init（P1 未加 `SetBankMask`）。三桥 `make_spec` 填公共字段，新字段暂为 0（P2 MMC3 桥填）。
- **P1-d**：新符号 `fceux11_mapper_event(ctx, kind, a, b, plan)`；`EVENT_HBLANK = 1`（a=scanline, b=scanline_ref）、`EVENT_PPU_CHR_READ = 2`（a=A&0x1FFF）；未知 kind → `BadSpec`（硬错）；现有三族返回 0 + 空 plan；`hook 变体 id` 常量 `HOOK_HB_NORMAL=0 / KICKMASTER=1 / PALSTARWARS=2`（进 profile/header）；C++ `HookHolder` 安装/置空 `GameHBIRQHook` 与 `PPU_hook`；`lib.rs` 守卫：`#[unsafe(no_mangle)]` 只准在 `ffi.rs`、非 ffi 模块不得出现 C-ABI 函数类型/指针（单向性）。
- **P1-e**：`dispatch.rs` 定义 `MapperBoard` trait（begin/power/write/resync/reset/event/state_len/snapshot/meta/cells_mut）+ `Family { name, owns, create }` 表（`nrom` / `datalatch` / `addrlatch` 三行，按表序首命中，未知 → `BadSpec`）；`ffi.rs` 的 create 与六入口全部收敛到 trait 调用；`MapperCtx` 持 `Box<dyn MapperBoard>` + `cell_table`。共享桥模板抽取完成（C.1）：三桥 223 / 341 / 376 行 → **151 / 230 / 282 行**，共享模板 `mapper_rust_bridge.cpp` 302 行 + `.h` 122 行；`addr_latch_read_handler` 不再有重复 `switch`，改为查同一 `kReads` 表（**P0 A.5-4 修正**：P0 只 grep 了 `src`；两测试 `unif_load_test.cpp:450` 与 `mapper_addrlatch_fingerprint_test.cpp:136` 实际调用它，故保留函数名、消除重复开关）。

### C.3 门禁与读数（P1 后实测）

| 门禁 | 读数 | 对比 P0 |
|---|---|---|
| 构建（全量 Release） | **EXIT=0**（最终全量 1125 步） | ✓ |
| 许可证头 | **EXIT=0**（scanned 678 / whitelisted 58 / OK；新增 C++ 文件含 GPL 头） | ✓ |
| `ctest -LE perf` | **68 / 68 passed**（新增 `mapper_p1_framework_test`；最终 76.16 s，冷态 151.60 s） | 67 → 68（+1 新锁） |
| `mapper_p1_framework_test` | **58 / 0** | 新增 |
| `mapper0_golden_test` | **64 / 0**（8 用例） | 逐字不变 |
| `mapper_latch_golden_test` | **615 / 0**（40 用例） | 逐字不变 |
| `mapper_addrlatch_golden_test` | **47 / 0** | 逐字不变 |
| `mapper_addrlatch_fingerprint_test` | **219 / 0**（18 板 / 162 步） | 逐字不变 |
| `mapper_byte_diff` | **175 案：169 pass / 6 skip / 0 fail** | 逐字不变 |
| `cargo test -p fceux11-mapper` | **152 passed / 0 failed**（P0 131 → +21：新模块与锁） | +21 |
| CI cargo 第一条（依赖 crate `--all-targets`） | **EXIT=0**（mapper 152/0；gba-core 249/2 ignored；…） | 全绿 |
| CI cargo 第二条（根 crate `--no-default-features --features gba`） | **EXIT=0**（303 passed / 0 failed / 20 ignored） | 全绿 |
| `bench_full_frame`（`--only`，baseline_v1.10；advisory） | **44.120 ms**（60 帧中位数） | P0 46.105 ms → **-4.3%**（单次读数含噪声；无回归；Q6=b 不新增硬门禁） |

三族零回归由既有 67 项 ctest（含全部金标 / 指纹 / byte-diff / mapper_load / unif_load）+ 上表读数逐字不变直接证明。

### C.4 变异腿（按能力设腿；红 → 还原绿全闭合）

| 腿 | 变异 | 红（门禁） | 还原 |
|---|---|---|---|
| **R1** 容量上限 | `MAX_PLAN_OPS` 32→31 | cargo test **编译失败**：`error[E0308]: mismatched types`（`plan.rs:193`，结构体字面量 32 槽 vs `MAX_PLAN_OPS` 31；exit 101） | 152/0 |
| **R2** op 编号 | `IrqEnd` 21→22 | cargo test **3 failed**：`op_kinds_are_stable_numbers` / `the_op_kinds_are_contiguous_from_one` / `the_mapper_constants_reach_the_generated_header` | 152/0 |
| **R3** cells 上限 | `MAX_CELLS` 24→23 | cargo test **2 failed**：`state_cells::the_table_is_bounded_at_max_cells` / `the_mapper_constants_reach_the_generated_header` | 152/0 |
| **R4** 标签顺序 | `build_ffi` 反向迭代 | cargo test **2 failed**：`state_cells::tag_order_is_insertion_order` / `cell_addresses_are_stable_across_growth_and_table_builds` | 152/0 |
| **R5** 进程级初值 | `isRevB` 初值 1→0 | cargo test **1 failed**：`state_cells::process_cells_keep_initial_values_and_survive` | 152/0 |
| **R6** 分派表 | addrlatch 行 `owns` 改错 | cargo test **8 failed**：`dispatch` 5 条（表 / create / meta / cells / event-begin）+ `ffi` 3 条（addrlatch dipswitch / event / no-cells） | 152/0 |
| **R7** 事件常量 | `EVENT_PPU_CHR_READ` 2→3 | cargo test **2 failed**：`events::event_kinds_are_frozen` / `the_mapper_constants_reach_the_generated_header` | 152/0 |
| **R8** 单向性守卫 | 在 `events.rs` 加 `#[unsafe(no_mangle)]` 导出 | cargo test **1 failed**：`tests::the_event_channel_is_one_way_on_the_rust_side` | 152/0 |
| **R9** 事件校验 | 去掉 `is_known_event_kind` 检查 | cargo test **1 failed**：`ffi::event_returns_empty_plans_for_existing_families`（未知 kind 被接受） | 152/0 |
| **CM1** 映射 op 16 | 执行器 `setchr1r` 忽略 `aux`（改 0） | C++ 锁 **1 failed**（chip/bank 映射） | 58/0 |
| **CM2** IRQ 撤销 | `IrqEnd` case 不调 `X6502_IRQEnd` | C++ 锁 **1 failed**（IRQ 线未释放） | 58/0 |
| **CM3** ANull handler | 删除 id 22 特判 | C++ 锁 **3 failed**（拒绝 / 未替换 / 读值） | 58/0 |
| **CM4** HookHolder | `release` 不置空 `PPU_hook` | C++ 锁 **2 failed**（释放 / 幂等） | 58/0 |
| **CM5** 标签顺序 | `register_cells` 逆序注册 | C++ 锁 **1 failed**（savestate chunk 顺序） | 58/0 |
| **CM6** 共享桥模板 | `snapshot_exact` 返回失败 | `mapper0_golden_test` **48 passed / 16 failed**（桥模板被真实使用） | 64/0 |
| **CM7** 32-op 容量 | `apply_plan` 截断到 16 op | C++ 锁 **2 failed**（`all 32 ops were applied` / `slot 31 … executed`） | 58/0 |

**未闭合 / 无对象的腿**：「hook 变体选择」（P1 只有常量 + 生成头锁，没有选择逻辑）、op kind 22 / 23（未实现）——**顺延 P2**（与 §2.8 的 r6 闭合情况一致）。

### C.5 遗留 / 未验证（诚实登记）

1. **未迁任何板**：P1 只是框架扩容；MMC3 的 41 个 Init 与 legacy 内核一字未动（P2 起迁）。
2. **op 22 / 23 未定义**：`SetupPrgMapping` / `SetupChrMapping` 按 R6（无板使用不加 kind）留 P1 之后按需再加；executor 的 kind 上限目前为 21（`1..=21` 连续锁）。
3. **`MapperSpec` 新字段未填**：三族桥 `make_spec` 保持 0；P2 MMC3 桥会填 `crc32/prg_kb/…`。D1=b 掩码改写仍留 C++ Init。
4. **事件行为尚无真实板消费**：event 锁只验证「三族空 plan + 未知 kind 硬错 + IRQ op 施加到 CPU 线」；HBlank/PpuChrRead 的板级语义在 P2/P3 落地并配指纹。
5. **blargg / F11QA 运行时**：同 P0，本机无 ROM/镜像快照，未复跑（冻结 JSON/baseline 未改）。
6. **P0 记录订正**：`addr_latch_read_handler` 在 `src` 内零调用方，但两处测试调用（C.2 P1-e）；已保留为单一 `kReads` 表派生查询。
7. **性能 A/B（= P1 出口第 3 条，未完全达成）**：本机单次 `bench_full_frame` 读数 46.105 → 44.120 ms（advisory，框架开销无回归）；但 Q6 / §五 要求的是 **legacy vs Rust** A/B，P1 不迁板 ⇒ **没有对照对象**，顺延 P2 首板（**待业主确认**）。**（r7 补记：P2 已完成 legacy vs Rust A/B，见附录 D.3）**
8. **§2.8「hook 变体选择」变异腿未闭合**：P1 只有常量与生成头锁，选择逻辑随 P2 的 board profile 落地后补腿。**（r7 已闭合：P2-M1，见附录 D.4）**
9. **G12 只完成 ①**：进程级 cell 的地址稳定 / 跨 ctx 存活 / 不入 ex-state 已锁（C.4 R5 + C++ 锁）；② legacy 侧同名静态量改访同一地址、③ 同进程二次装载用例属于迁板后工作（顺延 P2 / P4）。**（r7 已闭合 ②③：legacy 同址别名 + P2 测试的 mapper 4→134 二次装载用例，见附录 D.2/D.3）**

### C.6 出口自检

- P1-a..e 全部落地并各有锁项（C.2 / C.3 / C.4）；原 67 项 ctest + 三族金标/指纹/byte-diff 读数**逐字不变**。
- 变异腿 16 条（R1–R9 + CM1–CM7）全部实测红、还原后绿；「hook 变体选择」与 op kind 22 / 23 无实现对象，顺延 P2。
- **出口判定**：① 三族行为 / 指纹 / 门禁读数逐字不变 ✅；② 变异腿按能力闭合 ✅（已具备对象的能力全部闭合）；③ **性能 A/B ⚠️ 未完全达成**（无 legacy vs Rust 对照对象，仅框架开销读数入档；顺延 P2 首板，待业主确认）。
## 十三、附录 D · P2 执行记录（2026-12-18 实测）

> **P2 = 试点 3 板（mapper 4 / 165 / 134）迁到 Rust 后端；`mmc3.cpp` 内其余 38 个 Init 与 legacy 内核保持原样（P3/P4 继续）。**
> 版本号未动；未 push / 未 tag / 未发版（改动在工作树，待业主裁决提交）。

### D.1 改动面

| 面 | 文件 | 内容 |
|---|---|---|
| Rust MMC3 | `crates/fceux11-mapper/src/boards/mmc3/mod.rs`（新） | 三块板 profile/状态机：wraps（GENPWRAP/GENCWRAP/GENMWRAP + M134PW/M134CW + M165CWM）· FixPRG/FixCHR · CMD/IRQ/KT008/M134 写 · IRQ 时钟与三种 hook 变体 · M165 PPU 事件 · power/reset/resync · 17B/16B 快照 · cells 顺序 · 单测 |
| Rust 框架 | `plan.rs` · `core/mod.rs` · `dispatch.rs` · `lib.rs` | handler id **23–26**（MMC3 CMD/IRQ/KT008/M134 写）· `MapperSpec::mmc3()` 投影 · `Family` 表 **mmc3** 行（owns 4/165/134）· G2 名单加桥 · P2 源码守卫（G3/G9/G12）· 余量锁改 30/32 |
| C++ 桥 | `src/mapper_mmc3_rust.{h,cpp}`（新） | `Mmc3RustInit(info, board)` + 3 个 Init 蹦床（`Mapper4_Init` / `Mapper165_Init` / `Mapper134_Init`）· `Mmc3RustCart`（on_power/on_reset/on_close/save_mapper_state）· 4 个写 handler 转发器 · 单一 `GameHBIRQHook` + 165 `PPU_hook` 转发 + `HookHolder` 生命周期 · WRAM/CHRR/EXPR 注册（顺序 WRAM→KTEX/REGS…→CHRR→EXPR）· 掩码改写留 Init（D1=b）· power 后 `FCEU_MemoryRand`（读共享 `mmc3opts` 条件）· 注册表 4/165/134 条目 · 热路径 scratch `Plan` + 空事件跳过 apply_plan |
| legacy 收缩 | `src/boards/mmc3.cpp` · `mmc3.h` · `mmc3_variants_carts.h` · `mmc3_cart.h` · `cart_class.cpp` | 删除三块已迁板的 legacy Init/helper/Cart 子类与注册（4 / 165 / 134）· `mmc3opts` 改为 `extern uint8&` 引用 Rust 进程 cell；`isRevB` 改为引用进程 cell（经桥包装 `Mmc3ProcessCellOpts/IsRevB`，保持 G2：ABI 调用留在桥）· `mmc3_cart.h` 清空为占位（`Mmc3Cart` 类删除） |
| 测试 | `tests/f11qa/boards/mapper_mmc3_p2_test.cpp`（新，40 断言）· `mapper_load_test.cpp` · `tests/CMakeLists.txt` | 新 ctest 项；A1 名单 48→47；A2 控制改记录 plain-MMC3 handler 指针、165 探针改引擎可见 `VPageR==chr_ptr[0x10]`；A5 观测改 `mapper4_wram_visible()`（PRG chip 0x10 8 KiB + $6000 窗口 handler） |
| 构建 | `src/CMakeLists.txt` · `tests/CMakeLists.txt` | 新桥入 SRC_CORE；新 ctest 目标 |

### D.2 三板落地细节

- **mapper 4**：power = GenMMC3Power plan（23 op）+ M4Power 末尾 `A000B=(mirror^1)&1` / `SetMirror(mirror)`；Low-G-Man CRC32（0x93991433 / 0xaf65aa84）→ `ws=0`（无 WRAM，无 CheatRam / WRAM 窗口 op）；快照 17B 与 golden `mmc3.bin` 逐字节一致。HBlank 钩子经 Rust `ClockMMC3Counter` 走 `IrqBegin/IrqEnd` op 驱动 CPU IRQ 线。
- **mapper 165**：Init 分配 4 KiB CHRRAM（cells 中的 `CHRR`，桥按 tag 取出做 `SetupCartCHRMapping(0x10, …, 4096, 1)`），cells 顺序 KTEX,REGS,CMD,A000,A001,IRQR,IRQC,IRQL,IRQA,CHRR,EXPR；M165Power 先置 `EXPREGS[0]=0xFD` 再 GenMMC3Power，使 reset 的 FixCHR（cwrap=M165CWM）产生 16 个 CHR op（**power plan 共 30 op**）；16B 快照与 golden `mapper165.bin` 一致；PPU_hook 事件 0x1FD0/0x1FE0 → EXPREGS FD/FE → SetChr4r(0x10,…)/SetChr4。
- **mapper 134**：从 unregistered 移入注册表（单一拓扑；A1 名单 48→47）；power 用 M134PW/M134CW（EXPREGS[0]=0）并在末尾装 `$6001` 写 handler；reset 清 EXPREGS[0] 后 MMC3RegReset；16B MapperStrategyA 默认体（首 4B=134 LE）。快照/写入逻辑与 4/165 共用同一状态机。
- **G12 ②**：`mmc3.cpp` 的 `mmc3opts`（引用）与 `isRevB`（引用）指向 Rust 进程 cell；legacy 板（如 mapper 12 的 `isRevB=0` / `GenMMC3_Init` 的 `mmc3opts|=1`）与 Rust 板读写同一地址。**G12 ③**：同进程 mapper 4 → mapper 134 二次装载复刻 legacy 泄漏（`mmc3opts` bit1 残留 ⇒ 134 装上 $6000 CartBR/CartBW 窗口）；清 0 后 134 不装该窗口。
- **热路径优化（Q6 预算）**：初测 legacy→Rust `bench_full_frame` 为 **+3.35%**（超建议 ≤+2%）⇒ ① 桥内复用静态 `Plan g_plan{}` 代替每次栈上 388B memset；② Rust MMC3 的 power/write/event/reset/resync 入口只置 `plan.len=0`（不再清零 32 个 op；消费方只看 len/ops[..len]）；③ 事件返回空 plan 时桥直接返回，不调 `apply_plan`。复测降至 **+0.23%**（full_frame）/ **+0.57%**（hq）。

### D.3 门禁与读数（P2 后实测）

| 门禁 | 读数 | 对比 P1 |
|---|---|---|
| 构建（全量 Release） | **EXIT=0**（最终全量构建） | ✓ |
| 许可证头 | **EXIT=0**（scanned 680 / whitelisted 58 / OK） | ✓（+2 新 C++ 文件） |
| `ctest -LE perf` | **69 / 69 passed**（新增 `mapper_mmc3_p2_test`；187.65 s） | 68 → 69 |
| `mapper_mmc3_p2_test` | **40 / 0** | 新增 |
| `mapper_load_test` | 通过（10/10 主表；A1/A2/A5 全绿；165 探针 `VPageR[0..3] == CHR chip 0x10 buffer: 1`） | ✓ 名单同步 |
| `mapper0 / latch / addrlatch golden` | **64 / 615 / 47 / 219**（逐字不变） | 逐字不变 |
| `mapper_byte_diff` | **175 案：169 pass / 6 skip / 0 fail**（含 mmc3 与 mapper165 金标体） | 逐字不变 |
| `cargo test -p fceux11-mapper` | **166 passed / 0 failed**（P1 152 → +14） | +14 |
| CI cargo 第一条（依赖 crate `--all-targets`） | **EXIT=0**（mapper 166/0；gba-core 249/2 ignored；…） | 全绿 |
| CI cargo 第二条（根 crate `--no-default-features --features gba`） | **EXIT=0**（303 passed / 0 failed / 20 ignored） | 全绿 |
| 性能 A/B（advisory；`bench_tolerance_test --only=…`，legacy = c0dc9b7 旧可执行文件保留副本） | **`bench_full_frame`**：legacy 45.179 ms（5 轮均值）→ Rust **45.282 ms**（**+0.23%**）；**`bench_full_frame_hq`**：legacy 55.766 ms（3 轮均值）→ Rust **56.084 ms**（**+0.57%**） | P1 空；P2 补做，**预算 ≤+2% 内** |

说明：12 条 blargg MMC3 冻结失败与 4 条 kgmqa 的**冻结 JSON/基线未改动**；本机无 blargg ROM / 镜像快照，运行时未复跑（同 P0/P1，诚实登记）。25 个 MMC3 金标零漂移由 `mapper_byte_diff` 逐字通过覆盖。

### D.4 变异腿（P2 能力 + P1 顺延）

| 腿 | 变异 | 红（门禁） | 还原 |
|---|---|---|---|
| **P2-M1** hook 变体选择（P1 顺延） | `hook_variant_for_crc`: 去掉 0x5104833e→KickMaster | cargo test **2 failed**（`hook_variant_selection_is_frozen` / `hblank_clock_and_hook_variants`） | 166/0 |
| **P2-M2** Low-G-Man | `low_g_man ? 0 : …` 改为 `8` | cargo test **1 failed**（`mapper4_low_g_man_disables_wram`） | 166/0 |
| **P2-M3** 165 FD 种子 | `set_expr0(0xFD)` 改 `0xFE` | cargo test **1 failed**（`mapper165_power_plan_is_thirty_ops_and_matches_golden_body`） | 166/0 |

（P1 的 16 条变异腿记录仍在附录 C.4；其中「hook 变体选择」由 P2-M1 闭合。）

### D.5 登记 / 偏差

1. **容量预留口径更正**：P2 实测最坏单 plan **30 op**（165 power），> 原 P1 「−4 预留」28；`MAX_PLAN_OPS=32` 保持（余 2），§2.3 与 Rust 余量锁改为 30/32 口径。
2. **A1 名单 48→47**：mapper 134 注册后从 `kUnregisteredBoardPowerMappers` 移除。
3. **A2/A5 观测点迁移**：A2 generic control 改记录 plain MMC3 实际 handler 指针（mapper 4 已 Rust）；165 探针由 legacy `EXPREGS[0]` 改为引擎可见的 CHR chip 0x10 映射；A5 由 legacy `WRAMSIZE` 改为 `mapper4_wram_visible()`（chip 0x10 8 KiB + $6000 handler）。语义不变（锁契约不依赖 legacy 静态量）。
4. **G2 口径保持**：`mmc3.cpp` 不直接调 ABI；进程 cell 访问经桥包装 `Mmc3ProcessCellOpts/IsRevB`（桥是唯一 ABI 调用点）。
5. **删除已迁板 legacy**：`mmc3.cpp` 中 M4Power/M165*/M134*/三 Init 与 Mmc3Cart/Mapper165Cart 定义移除；`mmc3_cart.h` 置空占位；`cart_class.cpp` 对它的包含移除。
6. **未迁部分**：`mmc3.cpp` 其余 38 个 Init 仍走 legacy 内核（P3/P4）；共享 `WRAM`/`CHRRAM`/`EXPREGS` 等 legacy 静态量仍服务这些板（Rust 侧板用自有 cells）。
7. **运行时未复跑项**：blargg 12 + kgmqa 4 因本机无 ROM/镜像快照未跑（冻结记录未变）；P2 测试/金标/byte-diff 覆盖本地全部可跑面。
8. **性能读数定位**：advisory 单机读数；legacy 对照为 P2 前（c0dc9b7）保留的 `legacy_bench_tolerance_test.exe`；两次均在同一 60 帧 `fixtures/mapper_mmc3.nes` 基准上。

### D.6 出口自检

- P2 出口四项全部达成：三板（4/165 金标体 + 134 注册/加载）全绿 · 12 条冻结 blargg 记录不变 · 25 金标零漂移（byte_diff 169/6/0）· `mapper_load_test` A1/A2/A5 绿。
- P1 顺延项全部补齐：legacy vs Rust A/B（+0.23% / +0.57%，预算内）· hook 变体选择变异腿 · G12 ②③。
- 版本号未动；未 push / 未 tag / 未发版；P2 改动停留在工作树等待提交裁决。

- 版本号未动；未 push / 未 tag / 未发版；P1 改动停留在工作树等待提交裁决。

## 十四、附录 E · P3/P4 执行记录（2026-12-20 实测）

> **P3 = 其余 37 个 Init 全部迁到 Rust 后端；P4 = 双路径并存与外部耦合面收口（保留 legacy 内核给 28 个外部 .cpp，切分已迁路径，外部板迁移计划立项）。**
> 版本号未动；未 push / 未 tag / 未发版（改动在工作树，待业主裁决提交）。

### E.1 改动面

| 面 | 文件 | 内容 |
|---|---|---|
| Rust MMC3 | `crates/fceux11-mapper/src/boards/mmc3/mod.rs`（重写，~1200 行）· `boards/mmc3/tests.rs`（新，~1015 行） | 42 个板码（31 iNES + 11 UNIF sentinel）状态机：全部 wraps（GENPWRAP/GENCWRAP/GENMWRAP/GENNOMWRAP/M12CW/M37PW·CW/M44PW·CW/M45PW·CW/M47PW·CW/M49PW·CW/M52PW·CW/M74CW/M76CW/M114PWRAP/M115PW·CW/M119·TQWRAP/M134PW·CW/M165CWM/M191CW/M192CW/M194CW/M195CW/M196PW/M197CW/M198PW/M205PW·CW/M245CW·PW/M249PW·CW/TKSWRAP/GN45PW·CW）· 全部写 handler（含 114 置换表 / 196 地址置换 / 250 地址取值 / 406 地址置换 / GN45 地址取值 / M45 旋转寄存器 / M205 split 芯片）· 读侧状态（PPU/TKS 事件 / M12·M45·M115·M254 所需 cell）· power/reset/resync · cells（KTEX/REGS/CMD/A000/A001/IRQR/IRQC/IRQL/IRQA + CHRR/EXPR/CMDI/PPUC）· 17B（仅 4）/16B 快照 |
| Rust 框架 | `plan.rs` · `state_cells.rs` · `core/mod.rs` · `lib.rs` · `build.rs` | handler id **27–54**（23 写 + 5 读）并同步生成头；`StateCells::add_view(tag, exposed_len, capacity)`（EXPR 注册长度 = legacy AddExState 长度，后备 8 字节供 C++ 读 handler 与 Rust 访问未保存后缀）；`Mmc3Spec` 增 `split_prg_chip/split_chr_chip`；P2/P3 守卫升级（41 个 Init 在 mmc3.cpp 清零、bridge 41 蹦床、bridge 零 setprg/setchr/setmirror、G7 legacy 调用方 == 28 文件、mmc3 变体 Cart 清零） |
| C++ 桥 | `src/mapper_mmc3_rust.cpp`（重写）· `mapper_mmc3_rust.h` | profile 表覆盖 42 板码（prg/chr/wram/battery_from_info）；41 个 Init 蹦床（iNES 31 条注册 + 11 个 UNIF sentinel 经 `UnifMapperEntryRegister`）；27 个写转发器（各自带 handler id，避免 MSVC ICF 折叠导致 handler 身份相同）+ 5 个读 handler（M12/M45/M115/M254Wram/MMC6，读 Rust 拥有的 cell 指针）；HBlank hook 全板 + PPU hook（165 / 118 / TLSROM）；1 KiB HKROM MMC6 读写；WRAM/CHRR/cells 注册顺序与 legacy 一致 |
| C++ 执行器 | `src/mapper_rust_exec.cpp` | 23–54 全部 handler id 的 `static_assert` |
| legacy 收缩 | `src/boards/mmc3.cpp`（1655 → 449 行）· `mmc3_variants_carts.h` · `boards/registry.cpp` | 删除 37 个 Init、全部板级 wrap/write/power/reset 与 M195Power/M198PW 等；保留 legacy 内核（GenMMC3_Init/GenMMC3Power/MMC3RegReset/FixMMC3PRG/FixMMC3CHR/MMC3_CMDWrite/MMC3_IRQWrite/KT008HackWrite/GenMMC3Restore/共享静态量/pwrap·cwrap·mwrap）+ `m114_perm`（外部 h2288.cpp 依赖）+ Mapper116Cart/Mapper199Cart 的 on_power 与 116/199 两条注册；变体头只剩 Mapper116Cart/Mapper199Cart；registry.cpp 406 回退工厂改 `Mmc3RustCart` |
| 测试 | `tests/f11qa/boards/mapper_mmc3_p3_test.cpp`（新，73 断言）· `mapper_load_test.cpp` · `tests/CMakeLists.txt` | P3/P4 锁：31 iNES + 11 sentinel 单一拓扑、25 金标体、M12/M115/M254/M49 读 handler、118 PPU hook 生命周期、196/197/361/366 注册加载、Rust↔legacy 116/199 交替装载、UNIF TLROM/TKSROM 加载；A1 名单 47→43；A2/A-1 观测点改为 Rust 状态（savestate chunk / 读 handler / M45 读解码计数）；新 ctest 目标 |
| 文档 | 本计划 §十四 · `docs/plans/FCEUX11-外部MMC3派生板迁移-构建计划-2026-12-20.md`（新立项） | P3/P4 记录 + 外部迁移补偿承诺文档（28 调用方口径、分组顺序、G7 逐阶段收紧、锚优先） |

### E.2 落地细节

- **41 个 Init / 42 个板码**：P2 的 3 板 + P3 的 37 个 Init：已注册金标 23 板（12/37/44/45/47/49/52/74/76/114/115/118/119/192/194/195/198/205/245/249/250/254/406）+ 191（已注册无金标）+ 未注册 4 个号（196/197/361/366，迁移即注册）+ 11 个 UNIF-only Init（UNLMaliSB/TBROM/TEROM/TFROM/TGROM/TKROM/TLROM/TSROM/TLSROM/TQROM/HKROM，sentinel 306–316）。134 已在 P2，P3 计划清单中重复列出的 134 按实际执行核对（剩余 37，不是 38）。
- **进程级 cell**：Rust 初始化对 12/114 置 `isRevB=0`；`mmc3opts` 只在 wram/battery 时 OR（与 GenMMC3_Init 一致）；legacy 侧仍通过 `Mmc3ProcessCellOpts/IsRevB` 别名同一地址。
- **EXPR 视图长度**：EXPR cell 用 `add_view(tag, exposed_len, 8)`——savestate chunk 长度逐字保持 legacy（M12=2、M45=5、GN45=1、M196 无 EXPR 等），C++ 读 handler 可读未保存的 `EXPREGS[2]`（M12Read）/ `[5]`（M45Read）。
- **容量优化（≤32）**：M49/M52 的 power 先调一次板 Reset 再调 GenMMC3Power，首个 Reset 的 13 个映射 op 全部被 GenMMC3Power 末尾的 MMC3RegReset 覆盖，仅保留 `EXPREGS` 置 0 的初始化，避免 33/36 op 溢出；M245 的 cwrap 每次调用 FixPRG，FixCHR 8 次调用的中间 PRG 写入仅最后一次（`EXPREGS[0]=DRegBuf[5]`）可见，合并为末尾一次 FixPRG（17 op 而非 >32）。全 42 板码单 plan（power/reset/resync，含泄漏 mmc3opts 强制 WRAM 分支）由 Rust 单测断言 ≤32；最坏仍为 165 的 30 op。
- **M205 CartBW**：M205 的 Init 不分配 WRAM 且不映射 PRG-RAM 页，legacy `M205Write` 里的 `CartBW(A,V)` 在该板上是引擎空操作（guard 要求 PRGIsRAM 且 page 非空），Rust 侧以注释登记并省略。
- **C++ handler 身份**：MSVC /OPT:ICF 会把函数体相同的写转发器合并成同一地址（mapper_load_test 的 M45 窗口身份锁实测抓到）；修复 = 每个转发器调用 `forward_write(A,V,handler_id)`，不同立即数阻止折叠。
- **读 handler**：M12Read/M115Read 返回 `g_expr[2]`；M45Read 用 `g_expr[5]` 做 `A & (addr|(addr-1))` 判别并返回 DB|1/DB；MR254WRAM 在 `g_expr[0]` 为 0 时返回 `WRAM[A-0x6000]^g_expr[1]`；MAWRAMMMC6/MBWRAMMMC6 直接读写 1 KiB WRAM（HKROM）。
- **P4 双路径**：`mmc3.cpp` 只剩 legacy 内核 + 116/199 接线（449 行）；`mmc3_variants_carts.h` 只剩 `Mapper116Cart`/`Mapper199Cart`；G7 守卫实测 legacy 调用方 = 28 个 .cpp（27 板文件 + `mmc3_base_cart.cpp`）；bridge 侧零 `setprg*/setchr*/setmirror` 调用；交替装载用例覆盖 Rust 12 ↔ legacy 116/199 → Rust 37。
- **UNIF-only**：`find_mapper` 对 sentinel 306–316 仍返回 null；`find_mapper_by_init` 经独立 `UnifMapperEntryRegister` 列表解析；UNIF 测试用 `TLROM`（体 312）与 `TKSROM`（体 118 且装 PPU_hook）验证。

### E.3 门禁与读数（P3/P4 后实测）

| 门禁 | 读数 | 对比 P2 |
|---|---|---|
| 构建（全量 Release） | **EXIT=0** | ✓ |
| 许可证头 | **EXIT=0**（scanned 680 / whitelisted 58 / OK） | ✓ |
| `ctest -LE perf` | **70 / 70 passed**，0 failed（首跑 78.22 s；终验 88.67 s） | 69 → 70（+`mapper_mmc3_p3_test`） |
| `mapper_mmc3_p3_test` | **73 / 0** | 新增 |
| `mapper_mmc3_p2_test` | **40 / 0** | 不变 |
| `mapper_load_test` | **PASSED**（10/10）；A1 名单 47→43；A2/A-1 观测点随 Rust 状态迁移 | ✓ |
| `mapper0 / latch / addrlatch golden` | **64 / 615 / 47 / 219**（逐字不变） | 不变 |
| `mapper_byte_diff` | **175 案：169 pass / 6 skip / 0 fail** | 不变 |
| `cargo test -p fceux11-mapper` | **177 passed / 0 failed**（P2 166 → +11） | +11 |
| CI cargo 第一条（依赖 crate `--all-targets`） | **EXIT=0**（mapper 177/0；gba-core 249/2 ignored；f11qa 184/0；…） | 全绿 |
| CI cargo 第二条（根 crate `--no-default-features --features gba`） | **EXIT=0**（303 passed / 0 failed / 20 ignored） | 全绿 |

说明：12 条 blargg MMC3 冻结失败与 4 条 kgmqa 的冻结 JSON/基线未改动；本机无 blargg ROM/镜像快照，运行时未复跑（同 P0/P1/P2）。性能 bench 本轮未重跑（advisory；未改 plan 结构，仅新增 handler 直通转发）。

### E.4 变异腿（按能力设腿；红 → 还原绿全闭合）

| 腿 | 变异 | 红（门禁） | 还原 |
|---|---|---|---|
| **M1** 写分发窗口 | `Board::M114` 的 ExWrite 窗口 `0x5000..=0x7FFF` → `0x6000..=0x7FFF` | cargo mapper **175 passed / 2 failed**（`board_write_handlers_p2`、`reset_semantics_cover_clear_toggle_and_counter`） | 177/0 |
| **M2** TKS PPU 事件 | `EVENT_PPU_CHR_READ` 的 TKS 分支去掉 `TKSMIR[idx]`（mir = MI_0） | cargo mapper **176 / 1 failed**（`tks_ppu_event_and_mwrap_mode`） | 177/0 |
| **M3** EXPR 容量 | `add_expr_cell` 后备容量 8 → exposed_len | cargo mapper **176 / 1 failed**（`board_cells_order_and_lengths`） | 177/0 |
| **M4** M245 容量合并 | 关闭 M245 FixCHR 合并分支（退回逐 cwrap FixPRG） | cargo mapper **175 / 2 failed**（`all_board_plans_fit_the_32_op_capacity`、`board_245_write_and_power_stay_inside_capacity`） | 177/0 |
| **M5** Reset 清零 | 删除 `reset_into` 的 M37 `set_expr0(0)` | cargo mapper **176 / 1 failed**（`reset_semantics_cover_clear_toggle_and_counter`） | 177/0 |
| **M6** G7 守卫 | 在 `mmc3.cpp` 末尾临时加回 `void Mapper12_Init(CartInfo*)` 定义 | cargo mapper **176 / 1 failed**（`p2_migrated_mmc3_legacy_pieces_are_gone`） | 177/0 |
| **M7** C++ 读 handler | `Mmc3RustM254WramRead` 去掉 `^ g_expr[1]` 分支（恒返回 v） | `mapper_mmc3_p3_test` **72 / 1 failed**（MR254WRAM XOR 断言） | 73/0（重建后） |

### E.5 登记 / 偏差

1. **P3 清单重复列 134**：主计划 §四 P3 第 2 批含 134，但 134 已在 P2 迁移；实际 P3 落地 37 个 Init（38 减去 134），并补齐 P3 清单未列出的 191。
2. **Power 去重两处**：M49/M52（重复首 reset）与 M245（FixCHR 内逐 cwrap FixPRG 合并为末次）——最终映射/状态逐字等价，仅减少不可观测的中间 op；已由单测覆盖并登记。
3. **M205 CartBW 省略**：该板 wram=0 且未映射 PRG-RAM，legacy CartBW 在本板为空操作；已注释登记。
4. **测试观测点迁移**：A2/A-1 不再读写 legacy 全局 `EXPREGS/MMC3_cmd/DRegBuf`；改为 4 字节 savestate chunk + 读 handler 探测（M12Read / M45Read 计数解码）。A-1 无 reset 控制腿改到带 EXPR cell 的 47/115/249/254（74/118/119/191/192/194 在 Rust 侧没有 EXPR 注册，原 legacy 全局观测不适用）。
5. **A1 名单 47→43**：196 / 197 / 361 / 366 注册后移出 `kUnregisteredBoardPowerMappers`。
6. **v2.0.8+ 既有说明不影响**：未触发新 ABI 版本（仍 rev 5）；新增 handler id 27–54 为 16+ 段加性扩展，执行器 static_assert 全表锁。
7. **未迁部分**：legacy 内核仍保留给 28 个外部调用方（P4 允许的过渡岛）；外部板迁移计划已立项（§八 登记项 5）。
8. **运行时未复跑项**：blargg 12 / kgmqa 4 因本机无 ROM/镜像快照未跑（冻结记录未变）。

### E.6 出口自检

- **P3 出口**：41 个 Init 全部单一拓扑（31 iNES + 11 UNIF sentinel 经独立列表）✅；已迁路径零映射决策（mmc3.cpp 无任何已迁 Init/wrap/power/reset；bridge 无 setprg*/setchr*/setmirror）✅。
- **P4 出口**：28 个外部文件编译通过且行为不变（byte_diff 169/6/0、golden 64/615/47/219）✅；交替装载用例全绿 ✅；G7 调用方计数 == 28 ✅；外部迁移计划立项 ✅。
- **门禁**：构建 EXIT=0 · license OK · ctest 70/70 · cargo mapper 177/0 · 两条 CI cargo EXIT=0 · 7 条变异腿闭合。
- 版本号未动；未 push / 未 tag / 未发版；P3/P4 改动停留在工作树等待提交裁决。

## 十五、附录 F · P5/P6 收口记录（2026-12-21）

> **P5 = 已迁路径 legacy 删除已完成（P4 落地）+ 守卫/出口复核 + 变异腿闭合；P6 = CHANGELOG / AGENTS / tests.json / 版本 v2.1.4 / 计划归档。**
> 按业主指示：**不打 tag、不建 GitHub Release、不修改 `web/` 内容**；本地提交，push 等业主另行明示。

### F.1 剩余任务盘点与处置

| # | 剩余项 | 来源 | 处置 |
|---|---|---|---|
| 1 | P5 出口复核（G7 ①②③、守卫在位、M1–M7 变异腿） | §四 P5 | 复核通过：G7 ① 已迁 Init 零 legacy 调用（`p2_migrated_mmc3_legacy_pieces_are_gone`）· ② legacy 调用方 == 28 文件（`p3_mmc3_is_rust_backed_and_the_kernel_serves_28_external_files`）· ③ 已迁路径零 `setprg*/setchr*/setmirror`（同守卫）；M1–M7 红→还原绿见附录 E.4 |
| 2 | B.2 #1–#5 源文件注释订正 | §B.2 | 已落地：`mapinc_mmc3.h`（68 → 26 板文件 + mmc3.cpp，共 27 TU / 全族 75 Init）· `mmc3.cpp` 顶注（完整 31 iNES 号 + UNIF 指向）+ P4 legacy 说明 · `mmc3_base_cart.h`（P0 订正 + P2–P4 现状）· `mmc3_variants_carts.h`（116/199 Init 体位置）· `mmc3_cart.h`（全 41 板已迁占位说明） |
| 3 | B.2 #6 `tests/tests.json` 标题 | §B.2 | 已改为 `mapper 状态字节 vs golden_mapper/*.bin (175 cases / 158 unique / 152 golden)` |
| 4 | B.2 #7 `AGENTS.md` datalatch 行计数 | §B.2 | 已改为 **40 用例 / 615 断言** |
| 5 | B.2 #8 历史 addrlatch 计划行数注记 | §B.2 | 已加注 `mmc3.cpp 1866 行（非空行 1612）` |
| 6 | P6 CHANGELOG | §四 P6 | 新增 `[2.1.4] — 2026-12-21` 正式段（Changed / Added / Known limitations） |
| 7 | P6 AGENTS 治理表 + 门禁计数 | §四 P6 | 新增本计划归档行；`docs/plans/` 说明更新（外部板迁移计划仍在 `docs/plans/`，未开工）；`ctest -LE perf` 67 → **70** 项；mapper crate 基线 131 → **177** |
| 8 | P6 版本号 v2.1.4（业主明示） | 业主 2026-12-21 | `src/version.h` PATCH 3→4（NUMERIC **20104**，`FCEU_VERSION_STRING` / `FCEU_DISPLAY_VERSION` 硬编码串同步）· `CMakeLists.txt` 2.1.4 · `readme.md` 徽章 v2.1.4 |
| 9 | P6 计划归档 | §四 P6 | 本计划移入 `docs/history/plans/`，内容冻结（本文件） |
| 10 | P6 站点 12 语言页 | §四 P6 | **按业主指示跳过**（`web/` 未改；发版前需同步版本串/发布说明） |
| 11 | tag / Release / push | 业主补充指示 | **不做**（未打 tag、未建 Release；push 等业主另行指示） |

### F.2 终态读数（2026-12-21）

- 构建：全量 Release **EXIT=0**（version.h/CMake 变更后重建）；license **EXIT=0**（680 / 58 OK）；二进制版本串 **v2.1.4**（运行 `fceux11.exe --version` 或二进制串核实）。
- `ctest -LE perf`：**70/70 passed**（0 failed）。
- `cargo test -p fceux11-mapper`：**177 passed / 0 failed**。
- `mapper_byte_diff`：**175 案 / 169 pass / 6 skip / 0 fail**；golden **64 / 615 / 47 / 219** 不变；`mapper_load_test` PASS（A1 名单 43）。
- 版本号：**v2.1.4**（`FCEU_VERSION_PATCH = 4`，NUMERIC **20104**）；`CMakeLists.txt` 2.1.4；`readme.md` 徽章 v2.1.4；`web/` 未改。

### F.3 移交 / 未做

1. **外部 MMC3 派生板迁移**（28 个 legacy 调用方、116.cpp 例外）由 `docs/plans/FCEUX11-外部MMC3派生板迁移-构建计划-2026-12-20.md` 承接（仅立项，未开工）。
2. **`web/` 12 语言页** 与 `extract_release_notes` / Release 流水线未在本轮执行（按业主指示）。
3. blargg 12 条冻结失败 / kgmqa 4 条基线：本机无 ROM/镜像快照，运行时未复跑（冻结记录未改）。
4. 性能 bench 未重跑（advisory；P2 A/B +0.23% / +0.57% 在 ≤ +2% 预算内）。
