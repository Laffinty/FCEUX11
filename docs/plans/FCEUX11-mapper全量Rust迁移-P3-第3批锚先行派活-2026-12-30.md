# FCEUX11 — mapper 全量 Rust 迁移 · P3 第 3 批锚先行派活（P3-3A）

> **状态：r1 · 2026-12-30 · 派活（4 个 detached worker，锚先行，未迁任何板）**
> 计划：`docs/plans/FCEUX11-mapper全量Rust迁移-P3-第3批构建计划-2026-12-30.md`（r1）
> 协议：`docs/plans/FCEUX11-mapper全量Rust迁移-P3-族划分与并行执行协议-2026-12-27.md`（r8）
> 基线：`main` @ 派活提交（工作区干净）

---

## 〇、范围

第 3 批先做**风险「中」的 12 个族 / 21 个 legacy 板文件**，其中 6 个文件当前**无锚**：
`246.cpp`、`ks7012.cpp`、`famicombox.cpp`、`edu2000.cpp`、`ks7037.cpp`、`pec-586.cpp`。

本阶段**只做锚**：不迁板、不改产品源码、不分配 handler id / op kind / UNIF 板码。

---

## 一、稳定键 ↔ 当前生成器族号（r8 冻结）

> 第 2 批的 `origF02..origF49` 已被占用且族成员不同；第 3 批另起 `origH01..origH12` 命名空间，
> 文件名 / golden 键 / 探针表一律用 `origHxx`，**不得**用生成器当前族号当文件名。

| 稳定键 | 当前族 | 板文件 | iNES / UNIF | IRQ | 能力成因 | handler/cells/plan | 无锚 |
|---|---|---|---|---|---|---|---:|
| `origH01` | F03 | 34.cpp, 82.cpp, 99.cpp, lh32.cpp, 156.cpp, 177.cpp, 246.cpp, ks7012.cpp | 34, 82, 99, 125, 156, 177, 246 + UNIF KS7012 | none | B-cheat-cell | 3/3/0 | 2 |
| `origH02` | F07 | sc-127.cpp, famicombox.cpp | 35 | hblank | B-cheat-cell | 4/3/0 | 1 |
| `origH03` | F08 | 15.cpp, edu2000.cpp | 15 | none | B-cheat-cell | 3/3/1 | 1 |
| `origH04` | F26 | 164.cpp | 162, 163, 164 | hblank | B-cheat-cell | 6/5/0 | 0 |
| `origH05` | F27 | 112.cpp | 112 | none | B-cheat-cell | 3/3/2 | 0 |
| `origH06` | F28 | ks7037.cpp | UNIF-only（KS7037 / LH10） | none | B-cheat-cell, B-op9-mirrorw | 3/4/0 | 1 |
| `origH07` | F29 | pec-586.cpp | 257 | none | B-cheat-cell | 5/3/0 | 1 |
| `origH08` | F30 | 190.cpp | 190 | none | B-cheat-cell | 5/5/1 | 0 |
| `origH09` | F31 | 32.cpp | 32 | none | B-cheat-cell | 6/3/0 | 0 |
| `origH10` | F32 | 186.cpp | 186 | none | B-cheat-cell | 6/3/1 | 0 |
| `origH11` | F33 | 68.cpp | 68 | none | B-cheat-cell | 9/3/0 | 0 |
| `origH12` | F34 | sachen.cpp | 133,136,137,138,139,141,143,145,146,147,148,149,150,160,243 | none | B-op9-mirrorw | 11/23/4 | 0 |

---

## 二、分组（4 个 detached worker）

| Worker | worktree | 稳定键 | 板文件数 |
|---|---|---|---:|
| A | `build/wt-b3a` | `origH01` | 8 |
| B | `build/wt-b3b` | `origH02` / `origH03` / `origH04` / `origH05` | 5 |
| C | `build/wt-b3c` | `origH06` / `origH07` / `origH08` / `origH09` / `origH10` | 5 |
| D | `build/wt-b3d` | `origH11` / `origH12` | 2（sachen 单族 15 个 iNES 面 / 23 cells） |

---

## 三、方法（照 P3-2A，逐字沿用）

1. **探针**：`tests/f11qa/boards/mapper_b3<X>_anchor_probe.h`，`ScenarioDef` 表按稳定键分族，
   每个板一个 `BoardKind`；UNIF-only 板**直接调用公共 legacy Init 符号**，不造 `.unf` 夹具。
2. **组级锚测试**：`tests/f11qa/boards/mapper_b3<X>_anchor_test.cpp`，逐 step 拉取 golden 比对；
   父进程用 `std::system` 拉起自身 `--scenario <name> --out <tmp>` 做**子进程隔离**
   （清空 `GameHBIRQHook/GameHBIRQHook2/PPU_hook/GameStateRestore` → `ResetCartMapping()` →
   `SetupCartPRGMapping/SetupCartCHRMapping` → 板 `Init` → Power/Reset → 写读序列 →
   `GameStateRestore(0)` → `FCEUSS_SaveMS`），避免 legacy 文件级 static 跨板污染。
3. **捕获**：环境变量 `FCEUX11_MAPPER_B3<X>_CAPTURE=1` 跑一次，产物
   `tests/fixtures/golden_origHxx_fingerprint.txt` **捕获后冻结**，迁移阶段不得重捕获。
4. **快照字段**沿用 P3-2A：`p=`（20 个 CPU 2KiB 页）、`c=`（8 个 CHR 1KiB 页）、`m=`（4 个 nametable 页）、
   `cr=`、`i=`（IRQ 线）、`r=`（默认稳定读地址）、`rv=`（显式读步返回值）、`k=`（savestate chunks）。
5. **夹具填充**：PRG 4 MiB / 2KiB 页字节 `(((i>>11)&0xFF) ^ 0x60)`，CHR 2 MiB / 1KiB 页字节
   `(((i>>10)&0xFF) ^ 0xA5)`（让基于数据位的读锁存逻辑可被驱动）。
6. **注册**：在 `tests/CMakeLists.txt` **末尾追加**本组的测试可执行文件与 `add_test`（只追加，
   不改他人块；集成者统一解冲突）。

---

## 四、交付物

- 探针头 + 组级锚测试 + 各族 `golden_origHxx_fingerprint.txt`（冻结）。
- `tests/CMakeLists.txt` 的追加注册块。
- 交付文档 `docs/plans/agent/P3-3A-<X>.md`：稳定键↔族号映射、逐场景步数与覆盖清单、
   锚来源与捕获命令、特殊 legacy 怪癖、门禁读数、变异清单、**留给迁移阶段的资源需求**（只列需求，不落资源）。
- **一个 commit**（在自己的 detached worktree），不 push、不建分支。

---

## 五、约束（红线）

- **不迁板、不改产品源码**（`src/` 下除测试相关外零改动）。
- **不分配 handler id / op kind / UNIF 板码**；只在本组交付文档里列需求。
- 不新增 byte-diff case、不动 `mapper_cases/`、不动 `tests.json`、不动 A1 名单。
- 不 push、不建分支、不改版本号 / `CHANGELOG.md` / `AGENTS.md` / 主计划 / 本文件 / 协议。
- 独立 build 目录（如 `build/wt-b3a-build`）与 `CARGO_TARGET_DIR`，不抢主树 `build/`。

---

## 六、验收

- 构建 EXIT=0；`ctest -LE perf` 全绿；`cargo test -p fceux11-mapper --lib` / `-p fceux11-formats --lib` /
  `-p f11qa` 不回归；`scripts/license_headers/check.py` EXIT=0。
- 非 capture 复跑 `Passed: N Failed: 0`。
- **每条新断言 ≥ 1 个变异体**：注入 → 红 → 按字节还原 → 绿，全部闭合。
- 交付时报告：commit hash、golden 步数 / 场景数、断言数、变异数、门禁读数、遗留问题。

---

## 七、变更记录

| 轮次 | 日期 | 内容 |
|---|---|---|
| r1 | 2026-12-30 | 派活：12 个中风险族 / 21 文件 / 6 无锚；4 worker 分组；方法与交付格式照 P3-2A。 |
