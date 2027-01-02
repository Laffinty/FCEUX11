# FCEUX11 — mapper 全量 Rust 迁移 · P3 第 3 批构建计划

> **状态：r3 · 2027-01-01 · P3-3B 迁移已完成并收口；下一批 = 中高 6 族 / 高 25 族**
> **收口后现状（2027-01-02）**：主树终门禁 ctest **105/105** · mapper **706/0**；剩余 **31 族**（中高 6 / 高 25）· 44 个 legacy 板文件 · 无锚 **17**；收口件 `docs/plans/FCEUX11-mapper全量Rust迁移-P3-第3批迁移收口-2027-01-01.md`。
> 主线：`docs/plans/FCEUX11-mapper全量Rust迁移-构建计划-2026-12-26.md`（r23）
> 协议：`docs/plans/FCEUX11-mapper全量Rust迁移-P3-族划分与并行执行协议-2026-12-27.md`（r10）
> 上一批收口：`docs/plans/FCEUX11-mapper全量Rust迁移-P3-第2批收口-2026-12-29.md`

---

## 〇、结论

第 2 批 16 族迁完后，剩余 **43 族 / 67 个 legacy 板文件** 的 handler 需求合计 **274**，
而全局 id 只剩 `232..255` 共 **24** 个 ⇒ 不先解容量，下一批迁到一半必然撞号。

**裁决 D1：handler id 的唯一性范围从「全局」改为「每桥表 × 方向」。**
不改 ABI（rev 7 不动）、不改 `PlanOp` 布局、不改任何 op 编码。

---

## 一、裁决 D1 的证据（逐条来自代码）

1. `src/mapper_rust_exec.cpp` 用 `find_read(env, aux)` / `find_write(env, aux)` 在**当前桥**的
   `Env.reads` / `Env.writes` 里解析 handler id；表里没有该 id ⇒ `FCEU_PrintError` + 返回 false
   ⇒ 装载失败，**不是静默错配**。
2. 读表与写表是两个独立的 id 空间（`ReadHandlerEntry` / `WriteHandlerEntry`），
   `HANDLER_CART_BR = 0` 与 `HANDLER_CART_BW = 0` 同值不同表就是现成先例。
3. id 0（CartBR / CartBW）与 id 22（ANull，仅读）在查表**之前**被引擎特判 ⇒ 桥表里出现这两个 id
   会永远不被命中（不是错配，是死条目）。
4. 因此跨桥复用同一数字不会错配；真正的缺陷只有两种：**同一张表内重复**、**遮蔽引擎保留 id**。

---

## 二、守卫（与代码同提交）

`every_bridge_handler_table_has_unique_non_reserved_ids`（`fceux11-mapper` lib 测试，547 项之一）：

- 解析生成头 `src/rust/fceux11_rust.h` 的 handler `#define`，并解析每个桥文件自己的
  `constexpr` / `const` 别名（支持 `static_cast<...>()` 包装与链式别名，latch 桥的
  `kLatchWriteHandlerId` 就是这种）；
- 对每张 `kReads` / `kWrites` 表断言：表内无重复 id、id ≠ 0、读表 id ≠ 22、id ≤ 255；
- 断言扫描确实看到了表（`tables >= 12`、`entries >= 60`），防止「守卫什么都没查」也绿。

**变异 3/3 闭合**（注入 → 红 → 按字节还原 → 绿）：

| # | 变异 | 红读数 |
|---|---|---|
| M1 | `mapper_p3d_rust.cpp` 写表把 T-262 的 id 改成 80013-B 的 155 | 表内重复 id 155 |
| M2 | 读表把 EH8813A 的 id 改成 `0` | 遮蔽引擎 CartBR/CartBW |
| M3 | 读表把 EH8813A 的 id 改成 `300` | 不适配 u8 aux 字段 |

三次均 `restored_identical=true`，最终 `cargo test -p fceux11-mapper --lib` **547/0**。

---

## 三、资源账（r8 口径）

| 资源 | 现状 | 剩余 |
|---|---|---|
| **handler id** | 每桥表 × 方向唯一；单表可用 **253**（255 − 引擎保留 0/22） | 任何一族都够（当前单文件最大需求 11） |
| op kind | 1..27 已实装（27 = `SetPrg2r`） | 下一号 28 |
| cells | 单板最大需求 23 / 框架上限 24 | **只剩 1 格余量**（`sachen.cpp`） |
| plan | 估算上限 4 / 框架上限 32 | 充裕 |
| UNIF sentinel | 300..335 与 600..629 均已用满 | 新 UNIF-only 族需重新申请区间 |

---

## 四、批次范围与前置

- **范围**：先做风险「中」12 族（纯 B-* 能力，框架已具备）；再「中高」6 族；最后「高」25 族。
- **前置 1 · 锚先行**：剩余 **23 个无锚板**必须先补族级冻结指纹；UNIF-only 族只能走
  「Rust ↔ legacy 同进程对照」的族级指纹（全仓 0 个 `.unf` 夹具）。
- **前置 2 · 高风险族的额外门禁**：C1 tick 性能预算 ≤ +2%（阻塞项）、C2 音频 `golden_wav` /
  `golden_wav_hq` parity、C4 外设（eeprom / flash / barcode）建模。
- **登记项复核**：`mmc5` 已登记「不可迁」（GAP-M1/M2/M3）；VRC7 OPLL 合成留 C++；
  `mapper 218` legacy 岛、`116.cpp`、13 个未注册 legacy Init 按主计划 §八处置。

---

## 五、门禁

沿用第 2 批口径：构建 EXIT=0 · `ctest -LE perf` 只增不减 · `fceux11-mapper` / `fceux11-formats` /
`f11qa` crate 不回归 · `scripts/license_headers/check.py` EXIT=0 ·
`gen_unif_board_codes.py --check` 0 mismatch · `mapper_legacy_audit.py --self-test` 6/6 ·
每条新断言配变异体（注入 → 红 → 还原 → 绿）。

---

## 六、风险与 kill criterion

| # | 风险 | 处置 / kill |
|---|---|---|
| R1 | 同表撞号 | 守卫强制；**kill**：单表需求 > 253 ⇒ 拆桥或登记不迁 |
| R2 | cells 只剩 1 格余量 | **kill**：某族 cells > 24 ⇒ 登记不迁（不得靠截断绕过） |
| R3 | 锚缺口 | 未补锚不得迁（沿用第 2 批纪律） |
| R4 | 高风险族性能/音频 parity | tick 超 +2% ⇒ 该类退回「C++ 薄壳 + 登记」或「不迁」 |

---

## 七、变更记录

| 轮次 | 日期 | 内容 |
|---|---|---|
| r3 | 2027-01-01 | **P3-3B 迁移完成并收口**：12 族 / 21 文件 / 38 板面全部迁 Rust（4 worker + 4 合并提交）；主树终门禁构建 EXIT=0 · ctest **105/105** · mapper **706/0** · formats 171/0 · f11qa 185/0 · license 714/58 · UNIF 158/125/0 · 审计 6/6；变异 63/63；sentinel 630..634 落地（635..659 预留）；handler id 桥内 `constexpr` 方案实测可行（未动 plan.rs / build.rs / mapper_rust_exec.cpp）。 |
| r2 | 2026-12-30 | 锚先行（P3-3A）完成并收口：12 族 / 21 文件 / 39 场景 / 1126 步 / 1166 断言 / 46 变异；主树 ctest 101/101；构建配置统一为 Release。 |
| r1 | 2026-12-30 | 立项；裁决 D1（handler id 每桥表 × 方向唯一，不改 ABI）+ 守卫落地与变异 3/3；审计容量口径与协议 r8 同步。 |
