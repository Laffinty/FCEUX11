# FCEUX11 — mapper 全量 Rust 迁移 · P3 第 3 批迁移收口（P3-3B）

> **状态：r1 · 2027-01-01 · 12 个中风险族（`origH01`..`origH12`）/ 21 个 legacy 板文件全部迁 Rust · 主树终门禁全绿**
> 计划：`docs/plans/FCEUX11-mapper全量Rust迁移-P3-第3批构建计划-2026-12-30.md`（r3）
> 协议：`docs/plans/FCEUX11-mapper全量Rust迁移-P3-族划分与并行执行协议-2026-12-27.md`（r10）
> 派活：`docs/plans/FCEUX11-mapper全量Rust迁移-P3-3B-迁移派活基线-2027-01-01.md`（r2）
> 锚先行：`docs/plans/FCEUX11-mapper全量Rust迁移-P3-第3批锚先行收口-2026-12-30.md`（P3-3A）
> 基线：`main` @ `9a4bea0`（工作区干净 · Release · 未 push）

---

## 〇、结果

- 4 个 detached worker（A/B/C/D）全部交付并合入 `main`；**未 push、未建分支**。
- **12 族 / 21 个 legacy 板文件 / 38 个板面**迁到 Rust 后端；legacy 板文件就地裁剪为 trampoline（公共 Init 符号原名保留）。
- **变异体 63/63** 实跑闭合（A 15 / B 14 / C 19 / D 15）。
- **主树终门禁（Release 实测）**：构建 **EXIT=0** · `ctest -LE perf` **105/105** · `fceux11-mapper` **706/0** · `fceux11-formats` **171/0** · `f11qa` **185/0**（+ 集成 5/0、6/0、4/0）· `license_headers/check.py` **714 scanned / 58 allowed / EXIT=0** · `gen_unif_board_codes.py --check` **158 names / 125 rust / 0 mismatch** · `mapper_legacy_audit.py --self-test` **6/6**。

## 一、四家交付与合并

| Worker | 稳定键 | 板面 | worker 提交 | 合并提交 | 变异 |
|---|---|---|---|---|---:|
| A | `origH01` | iNES 34/82/99/125(LH32)/156/177/246 + UNIF KS7012(630) | `4cb7f5f` | `41176b3` + 集成者 `7707db3` | 15/15 |
| B | `origH02`–`H05` | iNES 35/15/162/163/164/112 + UNIF SSS-NROM-256(631)、EDU2000(632)、SC-127(35)、FS304(162) | `e118561` | `15751c0` | 14/14 |
| C | `origH06`–`H10` | UNIF-only KS7037(633)/LH10(634) + iNES 257(PEC-586)/190/32/186 | `1f76d51` | `1a6be95` | 19/19 |
| D | `origH11`–`H12` | iNES 68(+NTBROM) + sachen 15 面(133…243) + 15 个 UNIF 名 | `e268193` | `0871dff` | 15/15 |

四家各自 worktree 内 `ctest -LE perf` 均 **102/102**；合并后主树 **105/105**（101 基线 + 4 个迁移门禁 `mapper_p3e/p3f/p3g/p3h_migration_test`）。
集成者另落 `9a4bea0`（审计 `PLAN_BASELINE` rebase）。

## 二、集成期处置（按发生顺序，均已闭合）

1. **UNIF sentinel 新区间 630..659**（本批只用 630..634）：`KS7012`=630、`SSS-NROM-256`=631、`EDU2000`=632、`KS7037`=633、`LH10`=634；**635..659 预留给后续批次**。已核实 iNES 最大板号 547、`300..335` 与 `600..629` 已满、Rust crate 内无 ≥630 板码。
2. **handler id 改为「桥内 `constexpr` + Rust 族模块同名同值常量」**，**不动** `plan.rs` / `src/rust/build.rs` / `src/mapper_rust_exec.cpp`（第 2 批那套三处联动会让 4 个 worker 撞同一批共享文件）。D1 守卫同时支持生成头宏与桥内别名；四家实测全绿，且 `every_bridge_handler_table_has_unique_non_reserved_ids` 覆盖到全部新桥。
3. **桥的 handler 表必须命名 `kReads[]` / `kWrites[]`**——守卫只扫这两个固定名字（第 2 批 p3b 用 `kF11Reads[]` 属守卫盲区）。本批四座桥全部进守卫。
4. **`only_the_bridge_files_call_the_mapper_c_abi` 比的是排序集合** ⇒ `lib.rs` 两处桥名单必须保持字典序（`p3e < p3f < p3g < p3h`）。合并 C 时曾因追加顺序红过一次。
5. **worker D 的索引断言**（`FAMILIES[29]/[30]`）改为**按 name 查找**（与 A/C 一致），避免表增长后错位。
6. **`ffi.rs` 的 `create_leaves_the_out_struct_zeroed_on_failure`** 用 `s.board = 99` 当未认领板，99 归 origH01 后变红 ⇒ 改为 **26**（`dispatch.rs` 已把 26 钉为无族认领）。
7. **worker B 的板码偏离**：`FS304` 取 **162**（派活写 164）——`164.cpp` 内是 `MapperEntry{162,"",&UNLFS304_Init}`，而 C++ 门禁要求 `board_code == registry mapper_number`，取 164 会让 `gen_unif_board_codes --check` 报 mismatch。**按 162 落表**。
8. **`PEC-586` 计数口径**：虽 `ines_bmap.h` 注册了 257，但 `find_mapper_by_init` 解析不到 ⇒ 实测归 `unregistered_covered`。最终计数一律按**各家实测增量**求和，不按推测。
9. **`unif.rs` 板码合理性上界** `629` → **659**（区间天花板），注释同步写明已分配到 634。
10. **审计 `PLAN_BASELINE` rebase** 到合并后的树，`--self-test` 恢复 6/6（`9a4bea0`）。
11. ⚠️ **集成者的一次自我更正**：第一版冲突解析按内容猜冲突类型，把 `unif.rs` 里一处**文档注释冲突**当断言块覆盖，编译器报「macro expansion ignores `{`」才暴露；且 `git checkout --ours` **取的是索引而非 HEAD**（文件 `git add` 过就恢复不干净）。此后统一改为「`git checkout HEAD -- <file>` + 按 worker 的 diff 逐处显式应用」，并在提交前用脚本核对插入点确实落在目标函数体内。

## 三、计数（迁移前 → 现在）

| 指标 | 第 2 批收口 | P3-3B 收口 |
|---|---:|---:|
| iNES Rust / legacy | 151 / 84 | **184 / 51** |
| UNIF 名 Rust / legacy | 100 / 58 | **125 / 33** |
| Init 定义 Rust / legacy | 215 / 126 | **253 / 88** |
| 已注册 legacy Init | 113 | **75** |
| legacy 板文件 / 行数 | 65 / 15 506 | **44 / 12 646** |
| 族数（风险） | 43（低 0 / 中 12 / 中高 6 / 高 25） | **31（中高 6 / 高 25）** |
| 无锚板（生成器口径） | 23 | **17** |

冻结计数（`unif.rs` / `mapper_unif_table_test.cpp`）：`UNIF_RUST_BOARD_COUNT = 125` · covered **125** / legacy **33** · matched **64** / unregistered_covered **61**。

## 四、下一批的前置（留给中高 6 族 / 高 25 族）

- **中高 6 族**：`datalatch`(218) / `96` / `mmc2and4`(9,10) / `inx007t`(470) / `80`(80,95,207) / `dance2000`——能力面 C3 PPU hook / C4 镜像与 NT 映射；**4 个无锚板**（218、mmc2and4、inx007t、dance2000）须先补族级冻结锚。
- **高 25 族**：**13 个无锚板**先补锚；并先过三项额外门禁——**C1 tick 性能 ≤ +2%（阻塞项）**、**C2 音频 `golden_wav`/`golden_wav_hq` parity**、**C4 外设（eeprom / flash / barcode）建模**；`mmc5` 已按 Q1 登记不迁。
- **资源余量**（生成器实测）：handler 单表需求上限 **10** / 单表可用 253 · cells 需求上限 **10** / 框架上限 24 · plan 估算上限 4 / 32 · sentinel **635..659** 空闲。
- **锚纪律沿用**：12 份 `golden_origHxx_fingerprint.txt` 与四个组级锚门禁 `mapper_b3a..d_anchor_test` 全部冻结，迁移期不得重捕获。

## 五、登记项（本批不做，但不许忘）

1. **A1 名单 `kUnregisteredBoardPowerMappers` 未改**（243 / 246 / 257 仍在）：四家均按派活**未新增 `MapperEntryRegister` 块**，注册状态未变，`mapper_load_test` 在终门禁里绿。若将来为这些号补板级注册，必须同步移出。
2. **`tests/f11qa/boards/unif_load_test.cpp` 无需改**（worker D 在新增 16 个 UNIF 板码后实测全绿）。
3. **审计全量运行的退出码 2 仍是既有登记项**（Rust 桥入口计入 `only_def`），`--self-test` 6/6 才是门禁口径。
4. **环境经验**：后台构建默认 1 小时上限可能被终止（无编译错误）；`cargo test` 与构建共用 `CARGO_TARGET_DIR` 会刷新生成头时间戳导致 C++ 全量重编 ⇒ 变异期用独立 target 目录；本机 `python` 须用 Python 3.14 绝对路径；构建必须 **Release**。
5. **4 个 worktree（`build/wt-3b-a..d`）已在收口后清理**，只留 `main`。

## 六、变更记录

| 轮次 | 日期 | 内容 |
|---|---|---|
| r1 | 2027-01-01 | P3-3B 迁移收口：4 worker / 12 族 / 21 文件 / 38 板面迁 Rust；变异 63/63；主树终门禁构建 EXIT=0 · ctest 105/105 · mapper 706/0 · formats 171/0 · f11qa 185/0 · license 714/58 · UNIF 158/125/0 · 审计 6/6；sentinel 630..659 落地（本批 630..634）；handler id 桥内常量方案实测可行；11 项集成期处置入档。 |
