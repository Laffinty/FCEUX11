# FCEUX11 — mapper 全量 Rust 迁移 · P1-5 · UNIF 板名表下沉 + MMC3 profile 形式化

> **状态：P1-5 完成（r1）· UNIF 板名 → 板码归 Rust 所有 · MMC3 profile 镜像 + 双向锁 · 未迁任何板**
> 计划主线：`docs/plans/FCEUX11-mapper全量Rust迁移-构建计划-2026-12-26.md`（r12）
> 前序：P1-0（rev 6 定档）· P1-1（tick）· P1-2（音频 6 入口）· P1-3（全地址 PPU + hook2）· P1-4（op 9/10/22/23 + CheatRam 扩 cell）· 基线 `main` @ `f24963e`
> 记录日期：2026-12-27

---

## 〇、结论

1. **P1-5a · UNIF 板名表下沉**：`fceux11-formats::unif` 的 158 条 `UNIF_BOARDS` 表新增 `board_code: i32` 列（−1 = 未迁 legacy；≥ 0 = 该板 Init 在 Rust 侧注册的板码：iNES 号或 UNIF-only 哨兵 300..=335）。**Rust 成了板名 → {硬件 flags, 板码} 的单一口径**；C++ `unif.cpp` 在解析 UNIF 的 `mapper_no` 时**优先读 Rust 板码**（未迁板回落 registry 号）。
   - 板码表**由源码推导**（`scripts/mapper_audit/gen_unif_board_codes.py`：`unif_bmap.h` 名字集合 + P0 审计模型的 Rust/legacy 判定 + Init 蹦滩传入的 `*RustInit(info, code)` 常量解析），并带 `--check` 漂移门禁：当前 158 名 = **63 Rust + 95 legacy**（与 P0 面计数逐字一致）、`--check` 抽得 `mismatches 0`。
   - **未新增 ABI 符号**（G12 的「或维持 sentinel」分支）：`board_code` 加在既有 `UnifBoardInfo` 结构尾部，经**既有** `fceux11_rust_unif_lookup_board` 返回；`mapper ABI` 仍 rev 6、21 个符号不变。
2. **P1-5b · MMC3 profile 形式化（G13 允许的「或形式化」分支）**：新增 Rust `boards/mmc3/profiles.rs`——把 C++ `kProfiles[]` 的 74 行（code / prg_kb / chr_kb / wram_kb / battery_from_info / label）镜像为 `MMC3_PROFILES`，并把重复变成**双向锁**：
   - `the_cpp_profile_table_matches_the_rust_mirror` 直接**解析** `src/mapper_mmc3_rust.cpp` 的 `kProfiles[]` 块（经 `mapper_mmc3_rust.h` 的 `kMmc3Board*` 与文件内 `kSentinel*` 解析符号），逐行逐字段比对 → **改任一边都变红**（包括只改 C++ 不改 Rust、且无需重编 C++）；
   - `the_profile_table_covers_every_mmc3_board_code` 钉住行数 74、无重复且集合 == `ALL_BOARD_CODES`（与 `owns_board` 一致）。
   - **为何不把 `kProfiles[]` 从 C++ 删掉**：C++ 需要 `prg_kb` / `chr_kb` 在 `create` **之前**收缩 `PRGmask8` / `CHRmask1` / `CHRmask2`（掩码数学属引擎，不变式 1），而 rev 6 的 `MapperSpec` / `MapperInit` 布局冻结（不能加字段传回）。完整下沉需要 rev 7 新查询或掩码回流 ⇒ 与 rev 6 冻结 / 流水线纪律冲突，登记到 P-final 再议（见 §五）。G13 的另两项（hook 判定表、coolboy CFI 常量）同样登记。
3. **新门禁** `mapper_unif_table_test`（ctest **76 → 77**）：走真实 C++ `bmap[]` 表（同 `unif_load.cpp` 的 typedef + `#include "unif_bmap.h"`，非拷贝）：158 名全部在 Rust 表中、flags 两查询一致、41 个经 registry 解析的 Rust 板名**板码 == registry 号**、剩下 22 个外部 MMC3 派生 UNIF-only 板（从未按号注册）计数冻结、**Rust 覆盖冻结 63**、哨兵 317 不是 iNES 号（`find_mapper(317)==nullptr`）、NROM=0 / UNROM=2 / KOF97=317、未知板名两查询都不得命中；外加 `UnifBoardInfo` 布局 4 条 `static_assert`。
4. **既有路径零行为变化**：41 个已注册 Rust UNIF 板的 `mapper_no` 在修改前（registry 号）与修改后（Rust 板码）**逐值相等**（门禁锁定），95 个 legacy 板走原分支。`unif_load_test`（NROM / UNROM / C 类 6 块 UNIF-only 板）全绿。
5. **变异体 8/8 闭合**（6 条 Rust + 2 条 C++ 重建）；P1-5 不动 `plan.rs` / `mapper_rust_exec.*` / `mapper_rust_bridge.*`。

---

## 一、改动清单

| 文件 | 改动 |
|---|---|
| `src/rust/crates/fceux11-formats/src/unif.rs` | `UnifBoardInfo` 加 `pub board_code: i32`；新常量 `UNIF_BOARD_LEGACY = -1` / `UNIF_RUST_BOARD_COUNT = 63`；158 条表项逐条填 `board_code`（生成注入）；新测 3 条（计数/覆盖冻结 · 板码抽检 · 结构体布局锁）；模块文档更新 |
| `src/rust/crates/fceux11-mapper/src/boards/mmc3/profiles.rs` | **新文件**：`Mmc3Profile` + `MMC3_PROFILES`（74 行）+ `profile_for` + `MMC3_PROFILE_COUNT` + 2 条锁测试 |
| `src/rust/crates/fceux11-mapper/src/boards/mmc3/mod.rs` | `pub mod profiles;` |
| `src/unif_load.cpp` | 新增 `const char* UNIFBoardName(void)`（返回本次匹配的 `sboardname`） |
| `src/unif.cpp` | include 生成头 + extern 声明；解析 `mapper_no` 时先查 Rust `board_code`（≥0 用 Rust 值，否则用 registry 号；cart 工厂仍走 `find_mapper_by_init`） |
| `scripts/mapper_audit/gen_unif_board_codes.py` | **新脚本**：从源码推导 name→board code（`--check` 漂移门禁） |
| `tests/f11qa/boards/mapper_unif_table_test.cpp` | **新门禁**（ctest **76 → 77**） |
| `tests/CMakeLists.txt` | 注册新测试 |

---

## 二、G19 / G20 对应关系

| 守卫 | 本轮的落法 |
|---|---|
| **G19** UNIF 板名表与 sentinel 一致性 | C++ 门禁走真实 `bmap[]` 逐名查 Rust；已注册 41 名的 Rust 板码 == registry 号（哨兵 300..=316 全含）；22 个未注册外部板计数冻结（其板码由生成器从 `*RustInit(info, code)` 推导，固定在这个数目）；哨兵 317 不是 iNES 号 |
| **G20** 注册面覆盖锁（单调上升） | Rust 表 `UNIF_RUST_BOARD_COUNT = 63` 常量 + formats 测试断言 `covered == 63 && legacy == 95`；C++ 门禁同样断言 `covered == 63 && legacy == 95`。将来迁一块 UNIF 板，**必须同时**改 Rust 表项、`UNIF_RUST_BOARD_COUNT`、与两处计数断言（只增不减） |

---

## 三、变异体（8/8 实跑闭合）

> 脚本 `build/mapper_audit/_mut_p1_5.py`（一次性产物，不入库）；注入 → 红（命中预期断言）→ 还原 → 绿。

| # | 注入点 | 预期红点 | 实跑 |
|---|---|---|---|
| **M-G1** | `unif.rs` KOF97 板码 317 → 318 | formats `test_board_codes_have_their_expected_values` | RED-OK → GREEN-OK |
| **M-G2** | `unif.rs` VRC7 板码 −1 → 2 | formats `test_board_table_counts_and_coverage_are_frozen`（covered 64 ≠ 63） | RED-OK → GREEN-OK |
| **M-G3** | `unif.rs` `UNIF_RUST_BOARD_COUNT` 63 → 64 | 同上 | RED-OK → GREEN-OK |
| **M-G4** | `profiles.rs` mapper 4 的 prg_kb 512 → 256 | mapper `the_cpp_profile_table_matches_the_rust_mirror` | RED-OK → GREEN-OK |
| **M-G5** | `profiles.rs` mapper 4 的 code 4 → 5 | mapper `the_profile_table_covers_every_mmc3_board_code` | RED-OK → GREEN-OK |
| **M-G6** | `mapper_mmc3_rust.cpp` `{4, 512, 256, 8, ...}` 的 wram 8 → 4（**只改 C++，不重编**） | mapper 锁测试读源码 → `the_cpp_profile_table_matches_the_rust_mirror` | RED-OK → GREEN-OK |
| **M-G7** | `unif.rs` TKSROM 板码 118 → 119（重建） | C++ 门禁「board code mismatch for TKSROM」 | RED-OK → GREEN-OK |
| **M-G8** | `unif.rs` VRC7 板码 −1 → 2（重建） | C++ 门禁「UNIF Rust coverage is the frozen 63」 | RED-OK → GREEN-OK |

> 未配变异体的子句与原因：`unif.cpp` 的「Rust 板码优先」分支在合法树里与 registry 号**恒等**（这正是门禁证明的），把它改成永远用 registry 号不会改变任何输入下的行为 ⇒ 该行为等价重构不设变异体，由 G19 等价锁保证。

---

## 四、验证读数（实测）

| 门禁 | 读数 |
|---|---|
| Release 全量构建 | **EXIT=0** |
| `ctest -LE perf` | **77 / 77**（P1-4 的 76 + `mapper_unif_table_test`） |
| `cargo test -p fceux11-mapper --lib` | **210 / 0**（208 + 2 条 profile 锁） |
| `cargo test -p fceux11-formats --lib` | **171 / 0**（168 + 3 条板码锁） |
| `cargo test -p f11qa` | **185 / 0**（lib）+ **15 / 0**（集成） |
| `gen_unif_board_codes.py --check` | checked 158 · rust-covered 63 · mismatches 0 |
| 四族冻结指纹 / `unif_load_test` / byte-diff 176 案 | 逐字不变（ctest 全绿） |
| 许可证头 | 680 / 58 EXIT=0 |
| 变异体 | **8 / 8** 闭合 |

---

## 五、未做 / 后续

| 项 | 留给谁 | 备注 |
|---|---|---|
| `kProfiles[]` 从 C++ **删除**（真正单一来源） | P-final 前后再议 | 需要 C++ 在 `create` 前拿到 prg_kb/chr_kb：要么 rev 7 新查询（违背 P1-0 「不再出现 rev 7」），要么把掩码数学回流 Rust（违背不变式 1）⇒ 本轮选 G13 允许的「形式化」分支 |
| G13 其余两项（hook 判定板表、coolboy CFI 常量） | P3 / P-final | 本轮未动 |
| UNIF 板名表的 `.unf` 夹具锚 | P3 | 仓内仍 0 个 `.unf` 夹具 |

---

## 六、变更记录

| 轮次 | 日期 | 内容 |
|---|---|---|
| **r1** | **2026-12-27** | **P1-5 完成：UNIF 板名表下沉 + MMC3 profile 形式化。** ① formats `UnifBoardInfo` 加 `board_code`（158 条，63 Rust / 95 legacy；生成器 `gen_unif_board_codes.py` + `--check` 漂移门禁）；② `unif_load.cpp` 加 `UNIFBoardName()`，`unif.cpp` 解析 `mapper_no` 优先 Rust 板码（未迁板回 registry；等价锁保障零行为变化）；③ mapper 新 `boards/mmc3/profiles.rs`（74 行镜像 + `profile_for` + 2 条锁：源码解析 C++ `kProfiles[]` 逐字比对 / 覆盖 `ALL_BOARD_CODES`）；④ 新 C++ 门禁 `mapper_unif_table_test`（158 名命中 / flags 一致 / 41 名板码==registry 号 / 22 名未注册冻结 / 覆盖 63 / 哨兵非 iNES 号 / 布局 static_assert）⇒ ctest **76 → 77**；⑤ 变异体 **8/8** 闭合；⑥ 验证：构建 EXIT=0 · ctest **77/77** · mapper **210/0** · formats **171/0** · f11qa **185+15/0** · license **680/58** · `--check` 0 漂移。**未迁板、未改 ABI 符号与版本号。** |
