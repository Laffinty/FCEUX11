# FCEUX11 — mapper 全量 Rust 迁移 · P3 第 1 批收口（低风险有锚族：F01 / F05 / F15 / F47 / F48）

> **状态：P3 第 1 批完成（r1）· 5 族 / 21 个 legacy 板文件 / 23 个 iNES 面 / +3 UNIF 板名已迁 Rust 后端 · handler id 113..=146 已分配 · op 24/25 加性落地 · ABI 布局/版本号不变**
> 计划主线：`docs/plans/FCEUX11-mapper全量Rust迁移-构建计划-2026-12-26.md`（r17）
> 执行协议：`docs/plans/FCEUX11-mapper全量Rust迁移-P3-族划分与并行执行协议-2026-12-27.md`（r3）
> 前序：P1-0..P1-5（r6–r12）· S1+S2 / P2-0（r14）· D1/D2/D3 裁决（r15）· P2 试点收口（r16）· 本批前置框架 `67e1294`（op 24/25）
> 记录日期：2026-12-29 · 基线：`main` @ `67e1294`（op 24/25）

---

## 〇、结论

1. **P3 第 1 批 5 个族全部完成**：按协议 §1.4 选取「风险低 ∧ 锚缺口 0 ∧ 非 UNIF-only」族 —— **F01 / F05 / F15 / F47 / F48**；21 个 legacy 板文件 / 23 个 iNES 板号迁到 Rust 后端；UNIF 新增覆盖 **CC-21→27、Supervision16in1→53、SL12→116**（64 → **67** Rust / 91 legacy，`gen_unif_board_codes.py --check` 0 漂移）。
2. **锚先行（legacy 侧捕获，迁移后不重捕获）**：每族都新增族级行为指纹 `tests/fixtures/golden_f{01,05,15,47,48}_fingerprint.txt`，由多板独立子进程隔离 legacy 文件级 static 污染；迁移后同一 golden 逐字通过；既有 `mapper_byte_diff` 176 案 / `golden_savestate_hashes.json` / 四族指纹**零漂移**。
3. **框架前置（集成者，加性）**：`67e1294` 新增加性 op **24 SetPrg16r** / **25 SetPrg32r**（F05 的 supervision 53 需要；全仓多族后续亦需要），执行器 `setprg16r`/`setprg32r` 直调引擎，门禁 `mapper_op_prg16r32r_test`（ctest 80→81），无 ABI 布局/签名变更。
4. **未新增分支**：所有 worker 在 detached worktree 中作业并提交，集成者以 `git merge --no-ff <commit>` 合入 `main`（5 个合并提交）；结束后清理全部 worktree 与独立构建目录。
5. **主树门禁（合并后实测）**：构建 **EXIT=0** · `ctest -LE perf` **86/86** · mapper crate **316/0** · formats **171/0** · f11qa **185/0**（lib）· license **694/58 EXIT=0** · UNIF `checked 158, rust-covered 67, mismatches 0` · 审计 `--self-test` **6/6**（`PLAN_BASELINE` 已 rebase）· 变异体 **73/73** 闭合。
6. **未改版本号**（Q5：不中途发版）；未改 `ffi.rs`/`state_cells.rs`/`events.rs`/`mapper_rust_bridge.*` 的冻结面。

---

## 一、各族交付与提交

| 族 | 板（iNES 板号 / UNIF） | 锚提交 | 迁移提交 | 合并提交 | 指纹（legacy 捕获） | 门禁与变异 |
|---|---|---|---|---|---|---|
| **F01** | 62, 71, 72, 75 (vrc1), 79, 88+154, 108, 120 | `977ae8e` | `2a55d84` | `bf956cb` | `golden_f01_fingerprint.txt` 202 步 / 10 子进程场景 / 204 检查 | 本地 ctest 82/82 · mapper 254/0 · 变异 15/15 |
| **F05** | 27 (mihunche, UNIF CC-21), 36, 41, 46, 51, 53 (supervision, UNIF Supervision16in1), 57, 170 | `bb4fc41` | `f953b2e` | `5af71ed` | `golden_f05_fingerprint.txt` 12 场景 / 234 步 / 247 断言（27 CHR 8K/16K 两场景；53 四芯片组合；170 CPU DB） | 本地 ctest 82/82 · mapper 258/0 · UNIF 66 · 变异 18/18 |
| **F15** | 33+48 (33.cpp), 91, 116 (UNIF SL12) | `61a5f9d` | `a1a24c7` | `a904ea4` | `golden_f15_fingerprint.txt` 184 步（33:22 / 48:34 / 91:28 / 116:100）/ 189 断言 | 本地 ctest 82/82 · mapper 259/0 · UNIF 65 · 变异 12/12 |
| **F47** | 168 | `bf8af7d` | `573f813` | `5aacd5b` | `golden_f47_fingerprint.txt` 33 步 / 35 检查（legacy 两次捕获 SHA256 一致） | 本地 ctest 82/82 · mapper 252/0 · 变异 10/10 |
| **F48** | 188 (karaoke) | `9f147f0` | `29f4227` | `24e76cb` | `golden_f48_fingerprint.txt` 74 步 / 75 断言（ROM_size 两场景） | 本地 ctest 82/82 · mapper 251/0 · 变异 13/13 |

前置框架提交：`67e1294`（op 24/25；`mapper_op_prg16r32r_test`；变异 3/3）。集成者新增冻结测试：F47/F48 的 `the_f4{7,8}_handler_ids_are_frozen_and_disjoint`（变异 2/2：handler 号改位 → 冻结测试 + header-sync 红 → 还原绿）。

### 1.1 实现要点（每个 worker 的 `docs/plans/agent/Fxx.md` 为逐项细账）

- **Rust 板模块**：每族新增 `src/rust/crates/fceux11-mapper/src/boards/f{01,05,15,47,48}.rs`（纯状态机 + 单测；17/17/17/12/10 条模块单测）。cells 顺序/tag/长度逐字匹配 legacy `AddExState`（含 33/48 的 `IRQC/IRQL` 2B int16 LE、116 的 14 chunk 顺序、168 的 `REGS(1)+CRAM(65536)`、188 的 `LATC(1)`）。snapshot body 共用 16B `MapperStrategyA` 默认（`snapshot_exact(g_state,16)`），既有 `golden_mapper/mapper*.bin` 零漂移。
- **C++ 桥**：每族 `src/mapper_f{01,05,15,47,48}_rust.{h,cpp}`（GPL 头 + CRLF；共享模板 `mapper_rust_bridge.h`；context 生命周期按 P2 惯例，Close 由既有 `MapperStrategyA::on_close`/`release_mapper_resources` 清 hook）。
- **legacy 文件裁剪**：21 个板文件的 Init 改为 `FxxRustInit(info, code)` 蹦床，legacy 静态/函数/StateRegs 删除；`MapperEntryRegister` 注册/factory/Cart 类保持原样（154 仍不注册、A1 名单不变；116 的 `Mapper116Cart::on_power` 改为 `F15RustPower()`）。
- **特殊约定**：
  - **F05 / 53**：`g_bus.prg_ptr()[1]` / `[4]` 为加载期固定的多芯片事实；桥填 `spec.split_prg_chip = (prg_ptr()[1] != nullptr)` 与保留字节 `spec._pad2 = (prg_ptr()[4] != nullptr)`（**不改 MapperSpec 布局/字段名**）；Rust 按此分支到 `setprg8r/setprg16r/setprg32r`（op 2 / 24 / 25）或普通 `setprg8/16/32`。探针覆盖 53 四种 PRG 芯片组合（default / chip1_4 / chip1 / chip4）。
  - **F47 / 168**：`SetupCartCHRMapping(0x10, CRAM, 65536, 1)` 在 `MapperBoard::begin` 相位发 op 23（与 legacy Init 时机一致），桥 `create_context → register_cells → apply_begin`；CRAM 初值按 `FCEU_MemoryRand(..., true)` 重放（默认全 0，非默认 RAMInitOption 同图案）；不设 `info->Close`（loader 覆盖为 Cart forwarder）。
  - **F48 / 188**：桥在 create 时刻把 legacy `extern uint32 ROM_size` 写入 `spec.prg_banks_16k`；Rust `Sync` 用 `7 + (spec.prg_banks_16k >> 4)`；`ExtDev` 读由 C++ thunk 恒返回 3。
  - **F15 / HBlank**：仅 board 48/91/116 安装 `GameHBIRQHook`（33 不装）；Rust `event(EVENT_HBLANK)` 计 IRQ 并输出 `IrqBegin/IrqEnd`（op 20/21 aux=1）。
  - **mapper 27**：`golden_mapper/mapper27.bin` 仍缺 → byte-diff 保持既有 SKIP 语义；行为由 F05 族指纹完整覆盖。

---

## 二、共享资源与文件集成

- **handler id（全局预分配，113..=146）**：F01 113..=120（8 写）；F05 121..=136（13 写 + 3 读）；F15 137..=142（6 写）；F47 143..=144（2 写）；F48 145..=146（1 写 + 1 读 ExtDev）。
- **op kind**：仅 `67e1294` 的加性 **24 SetPrg16r** / **25 SetPrg32r**（`plan.rs` / `build.rs` / `mapper_rust_exec.cpp` + 执行器测试）。
- **UNIF**：`unif.rs` 三行 + `UNIF_RUST_BOARD_COUNT` 64→**67** + 测试 67/91；`mapper_unif_table_test.cpp`：covered 67 / legacy 91 / matched 45 / unregistered_covered 22。
- **`dispatch.rs`**：`FAMILIES` 最终 11 族顺序 `nrom, datalatch, addrlatch, mmc3, m90, vrc6, f01, f05, f15, f47, f48`（测试断言各索引归属）。
- **`plan.rs` / `build.rs` / `mapper_rust_exec.cpp`**：新增 34 个 handler 常量 + 生成的 #define + `static_assert`；`the_mapper_constants_reach_the_generated_header` 同步。
- **`lib.rs`**：C-ABI 调用者白名单与共享模板名单加入 5 个新桥；新增 F15/F48 迁移守卫；修复 F15 守卫函数与 F48 守卫函数合并处缺失的 `}`（集成者 1 行修复）。
- **`src/CMakeLists.txt` / `tests/CMakeLists.txt`**：5 个桥 .cpp；5 个族门禁 ctest（`mapper_f01_test` / `mapper_f05_test` / `mapper_f15_test` / `mapper_f47_test` / `mapper_f48_test`，ctest 81→**86**）。
- **`mapper_legacy_audit.py`**：`RUST_IMPL_FILES` 加 5 个桥；`PLAN_BASELINE` rebase（见 §四）。

---

## 三、变异体验证汇总（全部实跑：注入 → 红 → 还原 → 绿）

| 来源 | 条数 | 覆盖要点 |
|---|---:|---|
| 前置 op 24/25 | 3 | 执行器 setprg16r/setprg32r 漏 aux（各 3 检查红）、Rust `SetPrg16r` 24→26（3 条 Rust 锁红） |
| F01 | 15 | 8 板写/映射分支、62 reset、71 hardmirr、88/154 MSync、cells 顺序/宽度、power 窗口、桥 cells 注册、154 蹦床号、Reset 仅 62 |
| F05 | 18 | 每板至少一核心分支、27 CHR 尺寸、53 chip1/chip4 分支 + `_pad2` 传递、36/57/170 读 thunk、57 reset 步进、cells 顺序、写 handler 撞号 |
| F15 | 12 | 48 HBlank 阈值/IRQa 清零、91 饱和/IRQEnd、116 HBlank reload/decrement、VRC2 掩码、MMC1 fallthrough、state chunk 顺序、power 初值/窗口、桥 hb hook 安装（33 不装）/handler 表 |
| F47 | 10 | reg 位、begin SetupChrMapping 参数、power 顺序、cells 顺序、dummy 窗口、snapshot、桥 handler/cells 注册 |
| F48 | 13 | latche 写、Sync bit4 / 或 8 / ROM_size 分支、power `$C000`、cells、snapshot、resync、桥 `spec.prg_banks_16k=ROM_size`、ExtDev 3、bridge cells/handler 注册 |
| 集成者新增 handler 冻结测试 | 2 | F47 `143→147`、F48 `146→147`（各自冻结测试 + header-sync 红） |
| **合计** | **73 / 73** | 全部闭合，最终无残留 |

---

## 四、主树全量门禁读数（合并后实测，2026-12-29）

| 门禁 | 读数 |
|---|---|
| 完整构建（Release，`--parallel 6`） | **EXIT=0** |
| `ctest -LE perf` | **86 / 86 passed**（81 + 5 族门禁；含 byte-diff 176 案零漂移 / savestate / A1 / UNIF 表 / mmc3_p3） |
| `cargo test -p fceux11-mapper --lib` | **316 / 0**（240 + 5 族模块单测 73 + 5 个 handler 冻结测试 + 集成新增 F47/F48 冻结 2；合计 316） |
| `cargo test -p fceux11-formats --lib` | **171 / 0** |
| `cargo test -p f11qa --lib` | **185 / 0** |
| license `scripts/license_headers/check.py` | scanned **694** / allowed **58** / **EXIT=0** |
| `gen_unif_board_codes.py --check` | `checked 158 names, rust-covered 67, mismatches 0` |
| `mapper_legacy_audit.py --self-test` | **6 / 6**（`PLAN_BASELINE` rebase：ines_rust 119/legacy 116 · unif_rust 67/legacy 91 · init_rust 153/legacy 188 · registered_legacy_init 175 · unregistered 13 · legacy_files 120 · legacy_lines 20498） |
| `ninja -t deps` | `mapper_rust_exec.cpp.obj` `#deps 14`（>0） |

⚠️ **审计 `--expect-baseline` 仍以退出码 2 结束**：交叉核对 `only_def` 差集仅含继承自 P2-2 的 **`Vrc6RustInit`**（`mapper_vrc6_rust.cpp` 的非限定 `*RustInit` 定义被 Init 正则收入；本批 5 个桥的 `FxxRustInit` 均未进入该集合）；`--self-test` 6/6 绿、对表全「一致」。按 P2 先例未改交叉核对逻辑，仅如实登记。

---

## 五、已知限制 / 遗留（未纳入本批）

1. **跨装载 static 残留差异**：各 legacy 板静态在进程内跨 Load 保留 vs Rust 每 context 全新零态（单次装载内逐字一致；与 P2 m90 同类登记，探针按板/场景独立子进程捕获）。
2. **mapper 27**：`golden_mapper/mapper27.bin` 仍缺失，byte-diff SKIP；F05 族指纹为真锚。
3. **F05 / 53**：`MapperSpec._pad2` 作为 `prg_ptr()[4]` 存在性位（族内约定；布局/偏移锁不变，未改 ABI rev）。
4. **F47**：`SetupChrMapping` 走 `begin` 相位；`begin` 目前仅该桥使用（`apply_begin` 失败路径已覆盖）。
5. **F48 / 188**：`ROM_size` 在 `F48RustInit` 创建时捕获（loader 在 Init 后不改该值；等价性已由指纹/byte-diff 验证）。
6. **F47 的 vcvars 偶发卡顿**：并发构建下 `vcvars64.bat` 曾卡在 dotnet 探针；最终改用固定 INCLUDE/LIB/PATH 完成完整构建与 ctest 82/82（非产品问题）。
7. **后续批次**：P3 第 2 批（低风险无锚族，先补锚）、第 3 批（中/中高，需 op 9/10/22/23 等已具备，另需逐步预分配 handler id/新 op）、第 4 批（高：C1 tick / C2 音频 / C4 外设）。下一空闲 handler id 从 **147** 起；op kind 下一号 **26**。
8. **mmc5**：按 Q1/D2 不迁（保留 Known limitations）。

---

## 六、变更记录

| 轮次 | 日期 | 内容 |
|---|---|---|
| **r1** | **2026-12-29** | **P3 第 1 批收口完成（F01 / F05 / F15 / F47 / F48）**：① 前置 op 24/25（`67e1294`，3 变异）；② 5 族各自双提交（锚 + 迁移）在 detached worktree 完成，集成者 5 个 `--no-ff` 合并（`bf956cb`/`5af71ed`/`a904ea4`/`5aacd5b`/`24e76cb`），无新建分支；③ handler id 113..=146、UNIF 64→67、`dispatch.rs` 11 族；④ 主树门禁：构建 EXIT=0 · ctest **86/86** · mapper **316/0** · formats **171/0** · f11qa **185/0** · license **694/58** · UNIF 67/0 · 审计自检 **6/6**（基线 rebase）；⑤ 变异体 **73/73** 闭合；⑥ 清理 5 个 worktree 与独立构建目录（完成后核对只剩 `main` 工作树与 `main` 分支）；⑦ 未改版本号、未动 CHANGELOG 版本段；本批完成后集成者按流程推送 main。 |
