# FCEUX11 — mapper 全量 Rust 迁移 · P3 第 2 批迁移基线（pilot 后）

> **状态：r2 · 2026-12-29 · 16 族全部迁完并合入 `main`（本文件转为派活历史，内容冻结）**
> 主线：`docs/plans/FCEUX11-mapper全量Rust迁移-构建计划-2026-12-26.md`（r21）
> 协议：`docs/plans/FCEUX11-mapper全量Rust迁移-P3-族划分与并行执行协议-2026-12-27.md`（r7）
> 收口：`docs/plans/FCEUX11-mapper全量Rust迁移-P3-第2批收口-2026-12-29.md`
> 当前树：`main` @ `2dbf153` · 工作区干净

---

## 〇、pilot 结果

- `origF40`（mapper 222）与 `origF41`（mapper 471）已迁 Rust。
- 提交：`2422f1e`、`964666b`；合并：`488b3b4`。
- handler id：225 / 226；无 sentinel、无新 op。
- 既有 `golden_origF40/F41` 原样通过；pilot 门禁 `mapper_p3_pilot_test` 169/0。
- 主树：构建 EXIT=0 · `ctest -LE perf` **92/92** · mapper **340/0** · formats 171/0 · f11qa 185/0 · license 698/58 · UNIF 158/67/0 · 审计基线 rebase 后 self-test 6/6。
- pilot 变异 11/11 闭合；`PLAN_BASELINE` 已按 pilot 计数 rebase。

---

## 一、剩余 16 族（稳定键 → 当前生成器族号）

| 稳定键 | 当前族 | 文件数 | iNES / UNIF | 锚状态 |
|---|---|---:|---|---|
| origF02 | F01 | 8 | 151/166/167/206/226/233/230/244/354 + 42in1ResetSwitch/12-IN-1 | 已有 golden |
| origF03 | F02 | 8 | UNIF-only：80013-B/AX5705/BB/BS-5/EH8813A/GS-2004/GS-2013/HP898F | 已有 golden |
| origF04 | F03 | 5 | UNIF-only：KS7016/KS7031/KS7057/LE05/T-262 | 已有 golden |
| origF06 | F06 | 8 | 175/193/221/232/234 + N625092/AC08/64in1NoRepeat/KS7010 | 已有 golden |
| origF07 | F07 | 1 | UNIF-only：KS7013B | 已有 golden |
| origF11 | F09 | 5 | 28/132/172/173/216/225/255/228 + 22211 | 已有 golden |
| origF12 | F10 | 4 | 31/235 + 8157/70in1/70in1B | 已有 golden |
| origF14 | F12 | 3 | 117/183 + TF1201 | 已有 golden |
| origF19 | F16 | 2 | 181/185 + 13in1JY110 | 已有 golden |
| origF20 | F17 | 2 | 77 + Ghostbusters63in1 | 已有 golden |
| origF21 | F18 | 2 | 103 + KS7030 | 已有 golden |
| origF43 | F38 | 1 | UNIF-only：RT-01 | 已有 golden |
| origF44 | F39 | 1 | UNIF-only：DREAMTECH01 | 已有 golden |
| origF45 | F40 | 1 | UNIF-only：NovelDiamond9999999in1 | 已有 golden |
| origF46 | F41 | 1 | UNIF-only：MARIO1-MALEE2 | 已有 golden |
| origF49 | F42 | 1 | UNIF-only：SB-2000 | 已有 golden |

合计：16 族 / 53 个 legacy 板文件；锚已由 P3-2A 冻结，迁移不得重捕获。

---

## 二、迁移分组（4 个 detached worker）

| Worker | 稳定键 | 文件数 | 备注 |
|---|---|---:|---|
| A | origF02 / origF06 / origF07 | 17 | iNES + UNIF 混合；handler 预留 147..185 |
| B | origF11 / origF12 / origF14 | 12 | 含 HBlank；handler 预留 186..209 |
| C | origF19 / origF20 / origF21 / origF43 / origF44 / origF45 / origF46 / origF49 | 11 | gmalloc / op26 / UNIF-only；handler 预留 210..224、227..231 |
| D | origF03 / origF04 | 13 | UNIF-only；sentinel 预留 600..629 中的一部分 |

每个 worker：

1. 只迁移自己列出的稳定键；
2. 使用既有 `golden_origFxx_fingerprint.txt` 与组级锚测试，禁止重捕获；
3. 迁移后同一锚测试必须逐字通过；
4. 不得自行改 handler/op/板码；需求与实际不一致时停下回报；
5. detached worktree、独立 build dir、无分支、完成后清理。

---

## 三、资源

### handler id

pilot 已用 225 / 226。剩余预留：

```text
147..154  origF02
155..163  origF03
164..168  origF04
169..183  origF06
184..185  origF07
186..199  origF11
200..206  origF12
207..209  origF14
210       origF19
211..213  origF20
214..224  origF21
227       origF43
228       origF44
229       origF45
230..231  origF49
232..255  缓冲
```

### op kind

- op 1..26 已实装；op 26 `SetChr2r` 已有门禁与变异。
- 下一 op kind = 27；剩余 16 族未发现新的缺失 op。

### UNIF 板码

- 30 个新 sentinel 仍预留 600..629；不提前写 `unif.rs`。
- `22211→132`、`42in1ResetSwitch→226`、`N625092→221` 复用已有 iNES 板码。
- 迁移时由集成者按顺序落 `unif.rs` 与 UNIF 门禁计数。

### sentinel 分配（按 worker 组，避免撞号）

| Worker | UNIF 名称 | 预留板码 |
|---|---|---|
| A | 12-IN-1 | 600 |
| A | AC08 / 64in1NoRepeat / KS7010 / KS7013B | 601 / 602 / 603 / 604 |
| B | 8157 / 70in1 / 70in1B / TF1201 | 605 / 606 / 607 / 608 |
| C | 13in1JY110 / Ghostbusters63in1 / KS7030 / RT-01 / DREAMTECH01 / NovelDiamond9999999in1 / MARIO1-MALEE2 / SB-2000 | 609 / 610 / 611 / 612 / 613 / 614 / 615 / 616 |
| D | 80013-B / AX5705 / BB / BS-5 / EH8813A / GS-2004 / GS-2013 / HP898F / KS7016 / KS7031 / KS7057 / LE05 / T-262 | 617 / 618 / 619 / 620 / 621 / 622 / 623 / 624 / 625 / 626 / 627 / 628 / 629 |

worker 可在本地 worktree 临时写入这些行以跑门禁，但交付文档必须列出最终行；集成者统一解决 `unif.rs` 冲突与计数。

---

## 四、门禁与风险

- 当前主树基线：ctest 92/92 · mapper 340/0 · formats 171/0 · f11qa 185/0 · license 698/58 · UNIF 67/0 · 审计 self-test 6/6。
- A1 命中剩余 13 个号：226/230/233/244/354、221/232/234、216/225/228/255、235；迁移不应自动改变注册状态，集成时复核。
- F19/F20/F21/F46/F49 的 gmalloc / SetupCartMapping 按 F47 与 pilot 模式处理。
- UNIF-only 族不造 `.unf`，沿用族级同进程指纹。
- 迁移后需重新 rebase `PLAN_BASELINE`（每次 legacy 计数变化）。

---

## 五、变更记录

| 轮次 | 日期 | 内容 |
|---|---|---|
| r2 | 2026-12-29 | 16 族全部迁完并合入（B `9b8532a` / A `b338a90` / D `1cd9eda` / C `36d5be5`）；主树 ctest 97/97 · mapper 546/0 · formats 171/0 · f11qa 185/0 · license 706/58 · UNIF 158/100/0 · 审计 self-test 6/6；handler 147..231 与 sentinel 600..629 全部消耗，op 27 落地；本文件转为派活历史。 |
| r1 | 2026-12-29 | pilot 后建立剩余 16 族迁移基线；刷新族表/协议 r6，固定 handler/sentinel/op 资源与 4 worker 分组。 |
