# FCEUX11 — mapper 全量 Rust 迁移 · P3 第 2 批锚先行收口

> **状态：P3-2A 锚先行完成（r1）· 18 族 / 55 文件 / 42 真实无锚已全部有 legacy 冻结锚 · 未迁移任何板**
> 基线：`main` @ `7417dec`（4 个锚合并提交之后）
> 协议：`docs/plans/FCEUX11-mapper全量Rust迁移-P3-族划分与并行执行协议-2026-12-27.md`（r4）
> 执行基线：`docs/plans/FCEUX11-mapper全量Rust迁移-P3-第2批执行基线-2026-12-29.md`

---

## 〇、结果

- 4 个 detached worker 全部交付并已合入 `main`，无分支、无 push。
- 18 个低风险族的 42 个真实无锚文件全部完成 legacy 侧冻结锚；UNIF-only 族使用族级同进程指纹，没有造 `.unf` 夹具。
- 4 个组级锚门禁已注册，主树 `ctest -LE perf` **91/91**。
- 产品源码、handler/op 分配、`unif.rs` sentinel 均未改；本阶段只增加锚/测试/文档。

---

## 一、交付与合并

| Worker | 稳定键 | 锚提交 | 合并提交 | golden 步数 | 变异 |
|---|---|---|---|---:|---:|
| A | origF02 / origF06 / origF07 | `a765c14` | `84997f4` | 596 | 6/6 |
| B | origF11 / origF12 / origF14 | `bd8b3a9` | `9e28922` | 525 | 3/3 |
| C | origF19 / origF20 / origF21 / origF40 / origF41 | `d9f0fee` | `cc84432` | 259 | 2/2 |
| D | UNIF-only origF03 / F04 / F43 / F44 / F45 / F46 / F49 | `98dca6c` | `7417dec` | 378 | 3/3 |
| **合计** | **18 族 / 55 文件** | — | — | **1758** | **14/14** |

各组非 capture 断言：A 606/0、B 534/0、C 273/0、D 393/0；合计 1806 条断言全绿。

---

## 二、主树门禁

| 门禁 | 读数 |
|---|---|
| 构建 | EXIT=0 |
| `ctest -LE perf` | **91 / 91** |
| `cargo test -p fceux11-mapper --lib` | **317 / 0** |
| `cargo test -p fceux11-formats --lib` | 171 / 0 |
| `cargo test -p f11qa --lib` | 185 / 0 |
| license | scanned 694 / allowed 58 / EXIT=0 |
| UNIF | checked 158, rust-covered 67, mismatches 0 |
| 审计 self-test | 6 / 6 |

---

## 三、锚覆盖与迁移交接

- iNES/混合族：覆盖 power、写窗口与分支、读回、reset、StateRestore、state chunks、hooks；HBlank 族覆盖 scanline/IRQ 行为。
- UNIF-only 族：直接公共 Init + 同进程族级指纹；记录 UNIF 名称与 Init 符号映射。
- 特殊行为已在各族 `docs/plans/agent/P3-2A-*.md` 登记：
  - `origF20` 的 `setchr2r` 2 KiB CHR 常量映射（op 26 已在前置提交存在）；
  - `origF19/F20/F21/F46/F49` 的 gmalloc / SetupCartMapping；
  - `origF14/F40/F41` 的 HBlank / IRQ；
  - `origF03/F04` 的 `setprg8r/16r/32r`；
  - 234 的读驱动锁存、175 的 delay、N625092 的跨 Reset 静态等 legacy 怪癖。
- 迁移 worker 必须以这些 golden 为不可变锚，不得重捕获；迁移后同一测试必须逐字通过。

---

## 四、下一阶段

### P3-2B 迁移（下一批）

锚已齐，前置已齐：

- op 26 `SetChr2r` 已实现并有门禁；
- handler id 147..231 已预留，232..255 缓冲；
- 30 个 sentinel 板码 600..629 已预留，3 个 UNIF 名称复用 132/226/221；
- A1 名单命中 14 个号，迁移时复核注册状态，不自动删名单。

建议先做 **2B-0 pilot**：

- `origF40`（当前 F37，mapper 222，HBlank）；
- `origF41`（当前 F38，mapper 471，HBlank）。

选择理由：无 UNIF sentinel 依赖、无 op 26 依赖、handler 需求小，且 HBlank 事件通道已在 P1-3/F15 验证；适合验证「锚 → Rust 迁移 → 指纹 → 变异 → 合并」完整流水线。

pilot 通过后，再按基线文档的 4 组推进其余 16 族。

---

## 五、变更记录

| 轮次 | 日期 | 内容 |
|---|---|---|
| r1 | 2026-12-29 | P3-2A 锚先行收口：4 worker / 18 族 / 55 文件 / 42 真实无锚；1758 golden 步、1806 断言、14/14 变异；主树 ctest 91/91。下一阶段 = P3-2B 迁移，先做 origF40/F41 pilot。 |
