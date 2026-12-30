# FCEUX11 — mapper 全量 Rust 迁移 · P3 第 3 批锚先行收口（P3-3A）

> **状态：r1 · 2026-12-30 · 12 个中风险族的族级冻结锚全部交付并合入 `main` · 未迁任何板**
> 计划：`docs/plans/FCEUX11-mapper全量Rust迁移-P3-第3批构建计划-2026-12-30.md`（r1）
> 协议：`docs/plans/FCEUX11-mapper全量Rust迁移-P3-族划分与并行执行协议-2026-12-27.md`（r9）
> 派活：`docs/plans/FCEUX11-mapper全量Rust迁移-P3-第3批锚先行派活-2026-12-30.md`
> 基线：`main` @ 派活提交 `23c226c`

---

## 〇、结果

- 4 个 detached worker 全部交付并合入 `main`（无分支、无 push）；**未迁板、未改产品源码、未分配 handler / op / 板码**。
- 12 个中风险族（稳定键 `origH01`..`origH12`）的 **21 个 legacy 板文件**全部有族级冻结指纹；
  其中 6 个文件原本**无任何锚**（`246.cpp`、`ks7012.cpp`、`famicombox.cpp`、`edu2000.cpp`、`ks7037.cpp`、`pec-586.cpp`）。
- 合计 **39 场景 / 1126 步 / 1166 断言 / 46 变异全闭合**。
- 4 个组级锚门禁已入 ctest，主树 `ctest -LE perf` **101/101**。

---

## 一、四组交付与合并

| Worker | 稳定键 | worker 提交 | 场景 / 步数 | 断言 | 变异 |
|---|---|---|---:|---:|---:|
| A | `origH01`（34/82/99/lh32/156/177/246/ks7012） | `0b1edad` | 8 / 190 | 194 | 11/11 |
| B | `origH02`/`H03`/`H04`/`H05`（sc-127/famicombox、15/edu2000、164、112） | `368d3fe` | 8 / 249 | 262 | 12/12 |
| C | `origH06`..`H10`（ks7037、pec-586、190、32、186） | `ef2f73f` | 7 / 242 | 258 | 14/14 |
| D | `origH11`/`H12`（68、sachen 15 面） | `f1fa707` | 16 / 445 | 452 | 9/9 |
| **合计** | **12 族 / 21 文件** | — | **39 / 1126** | **1166** | **46/46** |

---

## 二、集成过程中的两处处置

1. **`tests/CMakeLists.txt` 的 union 合并吞掉了 `add_test` 收尾行**。四组都把注册块插在
   `v2.0.8 r9` 段之前的同一锚点，`git merge-file --union` 合并时把 A/B/C 三组的
   `WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})` 行丢掉，CMake 解析报错。
   处置：回退到 `23c226c` 后按锚点精确拼装（`base[:anchor] + 各组块 + base[anchor:]`）重做四次合并。
2. **构建配置口径统一为 Release**。主树 `build/` 原为空 `CMAKE_BUILD_TYPE`（Ninja 单配置，
   等同 Debug），而 CI 与仓库构建命令都是 Release。C 组的 `origH09`（mapper 32）
   `PREG:4` chunk 读的是 `uint8 preg[2]` 之外的相邻字节，Release 冻结为 `05ff0000`、
   Debug 为 `05ff0200` ⇒ 空 build type 下 `mapper_b3c_anchor_test` 红 2 步。
   处置：把主树 `build/` 重配为 `-DCMAKE_BUILD_TYPE=Release` 后全量重建，
   **四组锚门禁全绿，未重捕获任何 golden**（C 组本就是在 Release 捕获的）。
   附带收益：`crash_once_test` 在空 build type 下会 180 s 超时，Release 下正常通过。

---

## 三、主树门禁（Release，`main` 合并后实测）

| 门禁 | 读数 |
|---|---|
| 全量构建 | EXIT=0 |
| `ctest -LE perf` | **101/101**（97 + 4 个组级锚门禁） |
| `cargo test -p fceux11-mapper --lib` | **547/0** |
| `cargo test -p fceux11-formats --lib` | 171/0 |
| `cargo test -p f11qa` | 185/0（+ 集成 5/0、6/0、4/0） |
| `scripts/license_headers/check.py` | 706 scanned / 58 allowed，EXIT=0 |
| `gen_unif_board_codes.py --check` | 158 names / 100 rust / 0 mismatches |
| `mapper_legacy_audit.py --self-test` | **6/6** |

---

## 四、留给迁移阶段（P3-3B）的资源需求与登记项

- **handler id**：按 r8 的「每桥表 × 方向」规则由集成者发放；四组合计需求约 A 8 写、B 11（8 写 + 3 读）、
  C 25、D 3+11（只列需求，本阶段未落任何 id）。
- **cells**：`origH12`（sachen）需求 **23 / 框架上限 24** ⇒ 迁移期不得再为该族新增 cell；其余各族 3–5。
- **op kind**：四组均**无新 op 需求**（`246` 用既有 op 27 `SetPrg2r`；`origH06/H12` 用既有 op 9 `SetMirrorW`）。
- **UNIF 板码**：`KS7012`（origH01）、`SSS-NROM-256` / `EDU2000`（origH02/H03）、`KS7037` / `LH10`（origH06）
  需要新 sentinel 区间——`300..335` 与 `600..629` 都已用满，须由集成者重新申请。
- **A1 名单 / 注册**：`246.cpp` 当前**无 `MapperEntryRegister` 块**且 246 在 A1 名单内；mapper 243 在
  `mapper_load_test.cpp` 的 `kUnregisteredBoardPowerMappers` 内——迁移注册后须同步移除。
- **锚不可变**：12 份 golden 为 legacy 基线 `23c226c` 的冻结指纹，迁移期不得置各组的
  `FCEUX11_MAPPER_B3<X>_CAPTURE`。
- **审计口径提醒**：审计的「无锚板 23」**不含**族级指纹（口径写死在 `anchor_inventory`），
  因此本批补的 6 个文件不会让该数字下降。

---

## 五、下一阶段

P3-3B 迁移：按 `origH01` → `origH12` 的中风险 12 族推进（建议先做单族 pilot 验证
「锚 → Rust 迁移 → 指纹 → 变异 → 合并」流水线在新 handler 规则下的完整性），
迁移前须先解决 §四 的 sentinel 区间申请。

---

## 六、变更记录

| 轮次 | 日期 | 内容 |
|---|---|---|
| r1 | 2026-12-30 | P3-3A 锚先行收口：4 worker / 12 族 / 21 文件 / 6 原无锚；39 场景、1126 步、1166 断言、46/46 变异；主树 ctest 101/101；构建配置统一为 Release。 |
