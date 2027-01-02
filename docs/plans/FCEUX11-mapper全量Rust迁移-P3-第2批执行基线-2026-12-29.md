# FCEUX11 — mapper 全量 Rust 迁移 · P3 第 2 批执行基线

> **状态：r1 · 2026-12-29 · 采纳中期复核结论后的第 2 批派活基线**
> **快照说明**：本文件是第 2 批收口时点（2026-12-29）的记录，其中的族数 / 无锚数等读数为**当时值**；**当前活口径见族划分协议 r10**（31 族 / 中高 6 / 高 25 / 无锚 17 / 44 个 legacy 板文件，2027-01-02 刷新）。
> 主线：`docs/plans/FCEUX11-mapper全量Rust迁移-构建计划-2026-12-26.md`（r17）
> 协议：`docs/plans/FCEUX11-mapper全量Rust迁移-P3-族划分与并行执行协议-2026-12-27.md`（r4）
> 当前树：`main` @ `d310223` · 工作区干净 · CI #254 success

---

## 〇、结论

P3 第 2 批 = **低风险无锚族的锚先行**，不是直接迁移。

- 18 个低风险族 / 55 个 legacy 板文件 / 42 个真实无锚文件。
- 锚先行阶段只读 legacy、写族私有锚文件与交付文档，不改产品源码；可 3–4 个 detached worker 并行。
- 迁移前硬前置：协议/族表已刷新、审计锚盘点已修复、op 26 `SetChr2r` 已实现、sentinel 板码已预留、handler id 已预留。
- 用户禁止擅自建分支：worktree 必须 `git worktree add --detach`，完成后清理。

---

## 一、候选族（原协议族号 → 当前生成器族号）

| 原族 | 当前族 | 文件数 | 真实无锚 | iNES / UNIF | 关键能力 |
|---|---|---:|---:|---|---|
| F02 | F01 | 8 | 5 | 151/166/167/206/226/233/230/244/354 + 42in1ResetSwitch/12-IN-1 | 354 用 SetupChrMapping；12-IN-1 需 sentinel |
| F03 | F02 | 8 | 8 | UNIF-only：80013-B/AX5705/BB/BS-5/EH8813A/GS-2004/GS-2013/HP898F | setprg8r/16r/32r；8 个 sentinel |
| F04 | F03 | 5 | 5 | UNIF-only：KS7016/KS7031/KS7057/LE05/T-262 | setprg8r；5 个 sentinel |
| F06 | F06 | 8 | 6 | 175/193/221/232/234 + N625092/AC08/64in1NoRepeat/KS7010 | setprg32r；N625092 复用 221；3 个 sentinel |
| F07 | F07 | 1 | 1 | UNIF-only：KS7013B | 1 个 sentinel |
| F11 | F09 | 5 | 3 | 28/132/172/173/216/225/255/228 + 22211 | 22211 复用 132；无新 sentinel |
| F12 | F10 | 4 | 3 | 31/235 + 8157/70in1/70in1B | setprg16r；3 个 sentinel |
| F14 | F12 | 3 | 1 | 117/183 + TF1201 | HBlank；1 个 sentinel |
| F19 | F16 | 2 | 1 | 181/185 + 13in1JY110 | gmalloc + SetupChrMapping + setchr8r；1 个 sentinel |
| F20 | F17 | 2 | 1 | 77 + Ghostbusters63in1 | **需要 op 26 SetChr2r**；SetupPrg/Chr + gmalloc；1 个 sentinel |
| F21 | F18 | 2 | 1 | 103 + KS7030 | SetupPrgMapping + setprg8r + gmalloc；1 个 sentinel |
| F40 | F37 | 1 | 1 | 222 | HBlank；无 UNIF；A1 命中 222 |
| F41 | F38 | 1 | 1 | 471 | HBlank；无 UNIF |
| F43 | F40 | 1 | 1 | UNIF-only：RT-01 | plan 估算 6；1 个 sentinel |
| F44 | F41 | 1 | 1 | UNIF-only：DREAMTECH01 | 1 个 sentinel |
| F45 | F42 | 1 | 1 | UNIF-only：NovelDiamond9999999in1 | 1 个 sentinel |
| F46 | F43 | 1 | 1 | UNIF-only：MARIO1-MALEE2 | SetupPrgMapping；1 个 sentinel |
| F49 | F44 | 1 | 1 | UNIF-only：SB-2000 | gmalloc + setprg4r/8r + IRQEnd；1 个 sentinel |

---

## 二、锚先行分组（4 个 detached worker）

⚠️ **稳定键规则**：生成器重算会重编号族号；本批所有锚/测试文件名使用原始协议族号 `origFxx`，例如 `golden_origF02_fingerprint.txt`、`mapper_origF02_anchor_test.cpp`。当前生成器族号只写在交付文档的映射表里，不作为文件名。

| Worker | 族（原 → 当前） | 文件数 / 无锚 | 锚手段 |
|---|---|---:|---|
| A | F02→F01、F06→F06、F07→F07 | 17 / 12 | iNES byte-diff 或族指纹；UNIF 名称走族指纹 |
| B | F11→F09、F12→F10、F14→F12 | 12 / 7 | iNES + UNIF 族指纹；HBlank 事件覆盖 |
| C | F19→F16、F20→F17、F21→F18、F40→F37、F41→F38 | 8 / 5 | iNES/UNIF 混合；op 26、gmalloc、HBlank |
| D | F03→F02、F04→F03、F43→F40、F44→F41、F45→F42、F46→F43、F49→F44 | 19 / 19 | UNIF-only 族级冻结指纹（不造 `.unf`） |

锚先行纪律：

1. 锚必须从 legacy 侧捕获；迁移后不得重捕获。
2. 每族独立 golden 文件；多板/多场景用独立子进程隔离 legacy 文件级 static。
3. UNIF-only 族按 P0 推荐使用 Rust ↔ legacy 同进程族级冻结指纹。
4. 只写 `tests/fixtures/` 族私有锚、探针/测试与 `docs/plans/agent/<族>.md`；不改产品源码。
5. 锚提交先于任何迁移提交；每族两个 detached commits（锚 + 迁移）。

---

## 三、资源预留

### 3.1 handler id

按当前源码自定义 handler 名去重的保守上界为 85；下一空闲 id 为 147。

```text
147..154  F02→F01
155..163  F03→F02
164..168  F04→F03
169..183  F06→F06
184..185  F07→F07
186..199  F11→F09
200..206  F12→F10
207..209  F14→F12
210       F19→F16
211..213  F20→F17
214..224  F21→F18
225       F40→F37
226       F41→F38
227       F43→F40
228       F44→F41
229       F45→F42
230..231  F49→F44
232..255  缓冲
```

worker 交付需求清单后由集成者最终确认；不得自行改号。

### 3.2 op kind

- op 26 `SetChr2r` 已实现：`aux=chip, a=PPU address, b=bank`。
- 现有 op 24/25 覆盖 `setprg16r/setprg32r`；op 22/23 覆盖 SetupCartPRG/CHR；HBlank/IRQ 已有事件与 op 20/21。
- 下一 op kind 为 27；本批未发现其它缺失 op。

### 3.3 UNIF 板码

- 300..335 已全部占用；第 2 批需要 30 个新 sentinel。
- 建议预留 **600..629**（`ines_bmap.h` 当前最大板号 547，无碰撞）。
- 3 个 UNIF 名称复用已有 iNES 板码：`22211→132`、`42in1ResetSwitch→226`、`N625092→221`。
- **只预留，不提前写入 `unif.rs`**；每个族迁移时由集成者按顺序落表。

---

## 四、迁移前置与门禁

### 4.1 已完成前置

- 协议 r4 / 族表 CSV 已刷新到当前 61 族。
- 审计锚盘点已改为读取 `runner/mapper_cases/*.rs`；当前无锚 65。
- op 26 + `mapper_op_chr2r_test` 已实现；变异 2/2 闭合。
- 现有门禁：构建 EXIT=0 · op 门禁 4/4 · mapper 317/0 · license 694/58。

### 4.2 每族迁移出口

1. legacy 锚 golden 原样通过；
2. Rust 单测、族 C++ 门禁、byte-diff/UNIF 计数全绿；
3. 每条新断言有实跑变异体；
4. handler/op/板码需求清单与集成者分配一致；
5. detached worktree 清理后只留 `main`。

---

## 五、风险与注意

1. F20→F17 的 `setchr2r` 依赖 op 26；不得用 legacy 岛绕过。
2. F19/F20/F21/F46/F49 使用 `FCEU_gmalloc*` / SetupCartMapping；按 F47 的 cell + op 22/23 模式处理。
3. F14/F40/F41 是 HBlank 族；沿用 F15 的事件通道与 IRQ plan。
4. UNIF-only 族没有 `.unf` 夹具；不要临时造 `.unf`，使用族级指纹。
5. 30 个 sentinel 板码只预留；提前写 `unif.rs` 会把未迁板误标为 Rust 覆盖。
6. A1 名单命中 14 个号（226/230/233/244/354、221/232/234、216/225/228/255、235、222）；迁移不应自动改变注册状态，集成时复核。

---

## 六、变更记录

| 轮次 | 日期 | 内容 |
|---|---|---|
| r1 | 2026-12-29 | 采纳中期复核结论：建立 P3 第 2 批锚先行基线；刷新族表/协议、修复审计锚口径、预留 handler/sentinel、登记 op 26 前置。 |
