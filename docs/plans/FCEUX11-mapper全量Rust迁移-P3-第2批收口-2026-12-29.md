# FCEUX11 — mapper 全量 Rust 迁移 · P3 第 2 批收口

> **状态：r1 · 2026-12-29 · 16 族全部迁完并合入 `main`**
> **快照说明**：本文件是第 2 批收口时点（2026-12-29）的记录，其中的族数 / 无锚数等读数为**当时值**；**当前活口径见族划分协议 r10**（31 族 / 中高 6 / 高 25 / 无锚 17 / 44 个 legacy 板文件，2027-01-02 刷新）。
> 主线：`docs/plans/FCEUX11-mapper全量Rust迁移-构建计划-2026-12-26.md`（r21）
> 协议：`docs/plans/FCEUX11-mapper全量Rust迁移-P3-族划分与并行执行协议-2026-12-27.md`（r7）
> 派活基线：`docs/plans/FCEUX11-mapper全量Rust迁移-P3-第2批迁移基线-2026-12-29.md`（r2）
> 锚先行收口：`docs/plans/FCEUX11-mapper全量Rust迁移-P3-第2批锚先行收口-2026-12-29.md`（内容冻结）

---

## 〇、结论

P3 第 2 批的 16 个低风险族（稳定键 origF02/F03/F04/F06/F07/F11/F12/F14/F19/F20/F21/F43/F44/F45/F46/F49）
已全部迁到 Rust 后端并合入 `main`。**低风险族清零**；生成器当前为 **43 族 / 低 0 / 无锚 23**。

---

## 一、四组交付与合并

| 组 | 稳定键 | worker 提交 | 合并 | 变异 |
|---|---|---|---|---|
| B | origF11/F12/F14 | `f75ae1e` / `8633d96` / `b9f5bca` | `9b8532a` | **8/8** |
| A | origF02/F06/F07 | `221c6b9` / `64f186f` / `79db720` | `b338a90` | **10/10**（另登记 1 条缺口） |
| D | origF03/F04 | `c2ba5ca` / `a243a90` | `1cd9eda` | **11/11**（F03 5/5 + F04 6/6） |
| C | origF19/F20/F21/F43-F49 | `b9bf082` / `ddb2524` / `6049181` / `4f61418` / `240b4c4` / `e67d831` / `065e610` / `2587528` | `36d5be5` | **16/16** |

集成者另落三件：

- `fa6e37d` — op 27 `SetPrg2r`（origF04 的 ks7031/ks7057/le05 需要 2 KiB PRG 映射；D/C 两组各自 cherry-pick，合并时与主树逐字一致，自动收敛）。
- `8dfa8dd` — 补测 A 登记的覆盖缺口：mapper 244 的 `CHR_PERM` 行掩码 `& 7` 收窄为 `& 3` 原本不红；新增全 8×8 / 4×4 行列断言后变异精确变红（`CHR row 4 col 1`），还原 439/0 → 合并后 546/0。
- `2dbf153` — 审计 `PLAN_BASELINE` 与 `FRAMEWORK.handler_id_used_max`（101 → 231）rebase，`--self-test` 回到 **6/6**。

---

## 二、最终门禁读数（主树 `2dbf153`）

| 门禁 | 读数 |
|---|---|
| 全量构建 | **EXIT=0** |
| `ctest -LE perf` | **97/97** |
| `cargo test -p fceux11-mapper --lib` | **546/0** |
| `cargo test -p fceux11-formats --lib` | 171/0 |
| `cargo test -p f11qa` | 185/0（+ 集成 5/0、6/0、4/0） |
| `scripts/license_headers/check.py` | 706 scanned / 58 allowed，**EXIT=0** |
| `gen_unif_board_codes.py --check` | 158 names / **100** rust / **0** mismatches |
| `mapper_legacy_audit.py --self-test` | **6/6** |

---

## 三、覆盖变化（pilot 后 → 现在）

| 口径 | pilot 后 | 现在 |
|---|---:|---:|
| iNES 面 Rust / legacy | 121 / 114 | **151 / 84** |
| UNIF 名 Rust / legacy | 67 / 91 | **100 / 58** |
| Init 定义 Rust / legacy | 155 / 186 | **215 / 126** |
| 已注册 legacy Init | 173 | **113** |
| 未注册 legacy Init | 13 | 13（不变） |
| legacy 板文件 | 118 | **65** |
| legacy 行数 | 20318 | **15506** |

---

## 四、资源账

- **handler id**：0..231 已用（pilot 225/226；A 147..154 / 169..185；B 186..209；C 210..224 / 227..231；D 155..168），缓冲 232..255。
- **op kind**：1..27 已实装（27 = `SetPrg2r`）；下一号 28。
- **UNIF sentinel**：300..335 与 600..629 全部用满；3 个 UNIF 名称复用 iNES 板码（`22211→132`、`42in1ResetSwitch→226`、`N625092→221`）。

---

## 五、集成过程中的两处教训（下次合并照此办）

1. **文本 union 合并会破坏结构**。`git merge-file --union` 合并两侧的追加块时，会把 `mod tests` 提前闭合、
   重复 pilot 的 `impl MapperBoard for F40/F41`，并把测试块的收尾 `}` 截断。改为「从合并前主树重建 +
   按结构块插入」，且 impl 块必须**逐族精确提取**（不能整段截取）。
2. **`git show` 的 blob 是 LF**。仓库 `core.autocrlf=true` 且无 `.gitattributes`，工作树约定 CRLF；
   用 blob 字节写回工作树会把文件变成 LF，必须转回 CRLF。

---

## 六、未验证 / 登记项

- 未跑 `-L perf`、未跑 CI、未跑真实 GUI；未改版本号 / `CHANGELOG.md` / `AGENTS.md`。
- `mapper_legacy_audit.py` **全量运行**的交叉核对仍报 `Vrc6RustInit`（**P2 遗留，非本次引入**；`--self-test` 6/6 不受影响）。
- F46 未消耗 handler id（仅 `CART_BR`/`CART_BW`）；F49 的 230/231 按 READ=230 / WRITE=231 定（基线只写区间未指定顺序）。
- 剩余 43 族为中 / 中高 / 高风险，需先补齐对应框架能力或按批次另立计划。

---

## 七、变更记录

| 轮次 | 日期 | 内容 |
|---|---|---|
| r1 | 2026-12-29 | P3 第 2 批 16 族全部迁完并合入；门禁读数与资源账见 §二 / §四。 |
