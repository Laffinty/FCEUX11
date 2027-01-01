# P3 第 3 批 · Worker C 迁移交付文档（稳定键 origH06 / origH07 / origH08 / origH09 / origH10）

> **状态：迁移已交付**（detached worktree `build/wt-3b-c`，基于 main @ `2e24cb1`）
> 提交：本提交（detached commit，未建分支、未 push；见 `git log --oneline -1`）
> 约束遵守：未改版本号 / CHANGELOG / AGENTS.md / 主计划 / 派活基线；未触碰集成者独占文件（`mapper_load_test.cpp`、`tests.json`、`mapper_cases/`、`plan.rs`、`build.rs`、`mapper_rust_exec.cpp`、`ffi.rs`、`mapper_rust_bridge.*`、`PLAN_BASELINE`）；未重捕获任何锚（5 份 golden 零改动，`FCEUX11_MAPPER_B3C_CAPTURE` 未使用）
> 验证（Release 配置）：构建 **EXIT=0** · `ctest -LE perf` **102/102**（含 `#101 mapper_b3c_anchor_test`、`#103 mapper_p3g_migration_test`）· `cargo test -p fceux11-mapper --lib` **602/0** · `-p fceux11-formats --lib` **171/0** · `-p f11qa` **EXIT=0**（185 + 5/6/4）· license **708/58 EXIT=0** · `gen_unif_board_codes.py --check` **158 names / 103 rust / 0 mismatches** · 审计 `--self-test` **5/6**（仅 M6：`PLAN_BASELINE` 待集成者 rebase）· 变异 **19/19 闭合**（Rust 14 + 桥 5；另有 2 条首轮存活后经补测闭合，见 §五）

---

## 一、稳定键 ↔ 族 / 板文件映射

| 稳定键 | 族名 | Rust 模块 | legacy 文件（裁剪后） | 板面 | 板码 |
|---|---|---|---|---|---:|
| `origH06` | `h06` | `boards/h06.rs` | `src/boards/ks7037.cpp`（29 行） | UNIF-only `KS7037` / `LH10` | **633 / 634**（新 sentinel） |
| `origH07` | `h07` | `boards/h07.rs` | `src/boards/pec-586.cpp`（28 行） | iNES + UNIF `PEC-586` | **257** |
| `origH08` | `h08` | `boards/h08.rs` | `src/boards/190.cpp`（36 行） | iNES `190` | **190** |
| `origH09` | `h09` | `boards/h09.rs` | `src/boards/32.cpp`（35 行） | iNES `32` | **32** |
| `origH10` | `h10` | `boards/h10.rs` | `src/boards/186.cpp`（38 行） | iNES `186` | **186** |

- legacy 板文件就地裁剪为 trampoline（保留 GPL 头 / 原 include / 原 `MapperEntryRegister` 块 / 公共 Init 符号与 Init 名）：
  - `ks7037.cpp`：`void UNLKS7037_Init(CartInfo *info) { fceu11::P3GRustInit(info, 633); }` / `void LH10_Init(CartInfo *info) { fceu11::P3GRustInit(info, 634); }`
  - `pec-586.cpp`：`void UNLPEC586Init(CartInfo *info) { fceu11::P3GRustInit(info, 257); }`
  - `190.cpp`：`Mapper190_Init → P3GRustInit(info, 190)`（保留 register 块）；`32.cpp`：`Mapper32_Init → 32`；`186.cpp`：`Mapper186_Init → 186`
- 裁剪后五文件内**不含** `Sync` / `AddExState` / `StateRegs` / `info->Power` / `info->Reset` / `GameStateRestore` / `SetReadHandler` / `SetWriteHandler`（`lib.rs` 的 `orig_hNN_boards_are_rust_backed` 守卫扫描；实测无命中）。

---

## 二、逐族资源与实现要点

| 稳定键 | handler id（读 / 写） | cells（注册顺序 / 长度） | plan 轮廓（begin / power / Sync / write） | 备注 |
|---|---|---|---|---|
| `origH06` | 写 **236**（KS7037 与 LH10 共用） | `WRAM(8192)`、`CMD(1)`、`REGS(8)` | begin 1（SetupPrgMapping 0x10→cell0）；power KS7037 **14** / LH10 **12**；SyncKS7037 **9** op / SyncLH10 **7** op；write：`$8000` cmd=V&7 无 sync，`$8001/$9000/$9001/$9FFF` → regs[cmd]=V + Sync | `A & 0xE001` 分派；KS7037 无 CheatRAM、LH10 有（`cheat_ram(WRAM,8,0x6000)`）；`setmirrorw(reg2&1, reg4&1, reg3&1, reg5&1)`；LH10 `setmirror(0)` |
| `origH07` | 读 **232**（`$5000-$5FFF` br 表）、读 **233**（512K `$8000-$FFFF` ReadHi）、写 **237** | `WRAM(8192)`、`REG(2 暴露 / 8 容量)`、`LNT(4)` | begin 1；power **11**（4 MiB）/ **9**（512 KiB）；write **5**（4 MiB）/ **4**（512 KiB） | `is_512k = spec.prg_kb == 512`，桥 `spec.prg_kb = g_bus.prg_size()[0]/1024u`；桥写 thunk 先 `fceux11_mapper_write` → `PEC586Hack=(g_reg[0]&0x80)>>7` → `apply_plan`（复刻 legacy 顺序）；`P3GRustPec586Read = (DB & 0xD8) \| kPec586BrTbl[reg4>>4]`；`P3GRustPec586ReadHi` 复刻 512K 固定窗口 `((0x0107\|((A>>7)&0x0F8))<<10)\|(A&0x3FF)`；REG 用 `add_view(2, 8)` 以复现 `reg[4]` 越出 2 字节前缀仍可存 |
| `origH08` | 写 **238**（`$8000-$9FFF` Write89）、**239**（`$A000-$BFFF` WriteAb）、**240**（`$C000-$DFFF` WriteCd） | `PRGR(1)`、`CHRR(4)`、`WRAM(8192)`（**cell 索引 2**） | begin 1（SetupPrgMapping 0x10→`mem_cell(2)`）；power **14**（cheat_ram→CartBR/CartBW→三写窗→Sync 7 op→**最后 setmirror(MI_V)**）；write 命中 **7** op、未命中 0 op | `addr & 0xE000` 分派：0x8000→prgr=V&7、0xA000→chrr[A&3]=V&63、0xC000→prgr=8\|(V&7)；resync 只 Sync（不设 mirror） |
| `origH09` | 写 **241**（`$8000-$8FFF`）、**242**（`$9000-$9FFF`）、**243**（`$A000-$AFFF`）、**244**（`$B000-$BFFF`） | `WRAM(8192)`、`PREG(4)`、`CREG(8)`、`MIRR(1)` | begin 1；power **22**（Sync 14 + 4 写窗 + cheat_ram(8)）；write **14**（Sync） | `swap=(mirr&2)<<13`（`0x8000^swap` / `0xC000^swap`）；`setmirror((mirr&1)^1)`；`$B000`: `creg[A&7]`；PREG 为 4 字节确定性 cell（只写偏移 0/1，后两字节 0 ⇒ 复现 Release 冻结 `05ff0000`） |
| `origH10` | 读 **234**（`$4200-$43FF` M186Read 常量）、读 **235**（`$4400-$4FFF` SWRAM）、写 **245**（`$4200-$43FF`）、写 **246**（`$4400-$4FFF` SWRAM） | `WRAM(32768)`、`DREG(4)`、`SWRM(3072)` | begin 1；power **11**（SetChr8 + CartBR/CartBW + 4 窗 + cheat_ram(32) + Sync 3）；write **3**（Sync，无条件） | 保留 legacy 笔误 `regs[0]=regs[1]=regs[2]=regs[3]`；写守卫 `if (addr & 0x4203) != 0`（窗口内恒真，原样保留）；resync 只 Sync（不设 CHR / mirror）；桥 SWRAM 读写直通 SWRM cell（`A>=0x4400 && A<=0x4FFF`）；`M186Read`：4200→00、4201→00、4202→40、4203→00、其余 FF |

**共用桥** `src/mapper_p3g_rust.h`（41 行）+ `src/mapper_p3g_rust.cpp`（290 行）：
- 入口 `fceu11::P3GRustInit(CartInfo* info, uint32_t board)`；handler 常量 `constexpr uint8_t HANDLER_P3G_*`（桥）与 `pub const HANDLER_P3G_*`（`boards/hNN.rs`）同名同值，共 15 项；handler 表 `kReads[]`（4 项：232/233/234/235）与 `kWrites[]`（11 项：236..246），表内 id 唯一、无 0、无 22、≤ 255。
- `P3GRustInit` 流程：`release` 旧上下文 → 清 `g_reg/g_swram` → `make_spec` + `spec.prg_kb` → `create_context` → `register_cells` → `find_cell` 取 `WRAM`/`REG`/`SWRM` → `FCEU_MemoryRand(wram, wram_len, true)`（重放 `FCEU_gmalloc_unique` 的 WRAM 初值）→ `apply_begin` → 设 `Power` / `Close`（no-op）+`GameStateRestore = P3GRustStateRestore`；**不设 `Reset`**（五族 legacy 均无 `info->Reset`）。
- 5 族共用一套 `g_state`/`g_plan`；写 thunk 除 h07 外均走 `forward_write`。

**Rust 侧 guards**：`lib.rs` 新增 5 条 `orig_hNN_boards_are_rust_backed`（Init 蹦滩形态 + 桥必需符号 + forbidden 词扫描）+ 1 条跨语言常量锁 `p3g_handler_ids_match_between_the_bridge_and_the_rust_boards`（解析桥 `constexpr` 与 Rust `pub const` 全表 15 项）。

---

## 三、共享文件精确增量

| 文件 | 增量（精确） |
|---|---|
| `src/rust/crates/fceux11-mapper/src/boards/mod.rs` | `+5` 行：`pub mod h06;`..`h10;` |
| `src/rust/crates/fceux11-mapper/src/dispatch.rs` | `+394` 行：5 个 `use`、5 个 `impl MapperBoard for H06..H10`（含 `meta()`：`wram=null`、`battery=spec.battery!=0`）、5 个 `create_h06..h10`、`FAMILIES` 表尾追加 5 行、`names` vec 表尾追加 `"h06".."h10"`、名称查表断言块（按 `name` 查，不写死索引）、`create_dispatches_each_family_through_the_table` 追加 5 族断言。**未改 `an_unclaimed_board_is_a_bad_spec`** |
| `src/rust/crates/fceux11-mapper/src/lib.rs` | `+278` 行：两处桥名单各 +1（`src/mapper_p3g_rust.cpp`）；5 条 `orig_hNN_boards_are_rust_backed`；1 条跨语言 handler 常量锁（15 项 EXPECTED 表） |
| `src/rust/crates/fceux11-formats/src/unif.rs` | KS7037 `-1→633`、LH10 `-1→634`、PEC-586 `-1→257`；`UNIF_RUST_BOARD_COUNT 100→103`；冻结断言 `covered==103`、`legacy==55`；**上界 `<=629 → <=634`**（P3-3B 新 sentinel 区间 630..659 的最小抬升）；抽检 +`KS7037=633`/`LH10=634`/`PEC-586=257`；注释 103/55 |
| `scripts/mapper_audit/mapper_legacy_audit.py` | `RUST_IMPL_FILES` +1：`"src/mapper_p3g_rust.cpp"`；**未改 `PLAN_BASELINE`** |
| `src/CMakeLists.txt` | `SRC_CORE` 段 `mapper_p3c_rust.cpp` 行后 +1 行 `mapper_p3g_rust.cpp` |
| `tests/f11qa/boards/mapper_unif_table_test.cpp` | `matched==46 && unregistered_covered==54 → 46 / 57`、`covered 100→103`、`legacy 58→55`、注释同步（`57 of the 103`） |
| `tests/CMakeLists.txt` | **追加 14 行**：`fceux11_mapper_p3g_migration_test` 目标（`f11qa/boards/mapper_p3g_migration_test.cpp` + `git_info_stub.cpp`）+ `add_test(NAME mapper_p3g_migration_test ... WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})`，位于 `mapper_b3d_anchor_test` 块后、`# v2.0.8 r9 -- apply the vcpkg runtime PATH` 之前 |
| `src/boards/ks7037.cpp` `pec-586.cpp` `190.cpp` `32.cpp` `186.cpp` | 裁剪为 trampoline（-469 行；见 §一） |

**新增文件**：
- `src/rust/crates/fceux11-mapper/src/boards/h06.rs`（530 行）/ `h07.rs`（449）/ `h08.rs`（377）/ `h09.rs`（407）/ `h10.rs`（369）
- `src/mapper_p3g_rust.h`（41）/ `src/mapper_p3g_rust.cpp`（290）
- `tests/f11qa/boards/mapper_p3g_migration_test.cpp`（482 行，直接调 Rust mapper C ABI：7 个场景函数 `test_h06_ks7037`/`test_h06_lh10`/`test_h07_pec586`/`test_h07_pec586_512k`/`test_h08_190`/`test_h09_32`/`test_h10_186`，本地常量 232..246）
- `docs/plans/agent/P3-3B-C.md`（本文件）

未触碰：`mapper_load_test.cpp`、`tests.json`、`mapper_cases/`、`plan.rs`、`build.rs`、`mapper_rust_exec.cpp`、`ffi.rs`、`mapper_rust_bridge.*`、`mapper_p3{a,b,c,d}_rust.*`、其它族 `boards/*`、金标夹具、锚测试/探针。

---

## 四、门禁读数（最终树实测，Release / Ninja）

| 门禁 | 读数 |
|---|---|
| 全量构建 `cmake --build build-agent -j 2`（Release） | **FINAL_BUILD_EXIT=0** |
| `ctest --test-dir build-agent -LE perf --output-on-failure` | **102/102 passed, 0 failed**（CTEST_EXIT=0；含 `#101 mapper_b3c_anchor_test`、`#103 mapper_p3g_migration_test`；`#52 mapper_unif_table_test` 绿） |
| `cargo test -p fceux11-mapper --lib` | **602 passed; 0 failed; 0 ignored**（基线 547 → +55：模块单测 49 + 守卫/锁 6） |
| `cargo test -p fceux11-formats --lib` | **171 passed; 0 failed** |
| `cargo test -p f11qa` | **EXIT=0**（lib 185/0 + 集成 5/0、6/0、4/0 + doc-tests 0） |
| `python scripts/license_headers/check.py` | scanned **708** / whitelist **58** / OK / **EXIT=0** |
| `python scripts/mapper_audit/gen_unif_board_codes.py --check` | **checked 158 names, rust-covered 103, mismatches 0** / EXIT=0 |
| `python scripts/mapper_audit/mapper_legacy_audit.py --self-test` | **5/6**；仅 M6 红（`PLAN_BASELINE` 未 rebase，派活纪律要求集成者统一处理）：`ines_rust 151→实测 155`、`ines_legacy 84→80`、`unif_rust 100→103`、`unif_legacy 58→55`、`init_rust 215→221`、`init_legacy 126→120`、`registered_legacy_init 113→107`、`legacy_files_registered 65→60`、`legacy_lines_registered 15506→14899`（unregistered_legacy_init 13=13 一致） |

---

## 五、变异体验证（19/19 闭合；另有 2 条首轮存活后经补测闭合）

> 规则：注入 → 跑门禁判红 → 按字节还原 → 复跑确认绿。Rust 侧门禁 = `cargo test -p fceux11-mapper --lib`（602 测试，每次还原后均 GREEN-OK）；桥侧门禁 = `fceux11_mapper_b3c_anchor_test`（258 断言，`Passed / Failed` 读数如下）。还原后桥文件 `src/mapper_p3g_rust.cpp` 已核对无变异残留（`NO_MUTATION_RESIDUE`），且最终全量重建 + ctest 覆盖「还原→绿」。

| # | 侧 | 注入点与变异 | 门禁与实跑红读数 | 还原后 |
|---|---|---|---|---|
| R1 | Rust | `h06.rs` SyncKS7037 `SetPrg4r(0xA000, !3)` → `!2` | mapper `h06::ks7037_power_syncs_and_installs_the_four_windows`（599/1） | GREEN-OK |
| R2 | Rust | `h06.rs` `setmirror_w` 第 2 页 `reg(4)` → `reg(5)` | **首轮存活**（原单测只断言 v0；C++ 迁移门禁亦存活）→ 补单测 `h06::ks7037_setmirrorw_pages_follow_regs_2_4_3_5`（reg2/reg4/reg3/reg5 逐页）后 **RED-OK** | GREEN-OK |
| R3 | Rust | `h07.rs` `is_512k` `prg_kb==512` → `==256` | mapper `h07::is_512k_selects_the_power_initial_value_and_read_handler` + `is_512k_sync_branches_on_reg0_bits`（598/2） | GREEN-OK |
| R4 | Rust | `h07.rs` `BS_TBL[0]` `0x03→0x00` | **首轮存活**（golden 与单测均未抽样 index 0）→ 补单测 `h07::bs_table_maps_every_index_to_prg16_halves`（0x00/0x05/0x0E/0x40/0x7F）后 **RED-OK** | GREEN-OK |
| R5 | Rust | `h07.rs` power `reg0=0x0E` → `0x0F` | mapper `h07::non_512k_power_uses_the_bs_table_and_installs_all_windows`（599/1） | GREEN-OK |
| R6 | Rust | `h08.rs` `chrr = V&63` → `V&31` | mapper `h08::writeab_indexes_chrr_by_addr_low_bits_and_masks_to_six_bits`（599/1） | GREEN-OK |
| R7 | Rust | `h08.rs` power `setmirror(1)` → `0` | mapper `h08::power_installs_windows_syncs_then_sets_vertical_mirror`（599/1） | GREEN-OK |
| R8 | Rust | `h09.rs` `swap=(m&2)<<13` → `<<12` | mapper `h09::mirror_bits_select_mirror_mode_and_window_swap` + `resync_repeats_sync_and_reset_is_empty`（598/2） | GREEN-OK |
| R9 | Rust | `h09.rs` `setmirror((m&1)^1)` → `m&1` | mapper `h09::mirror_bits_select_mirror_mode_and_window_swap` 等（599/1） | GREEN-OK |
| R10 | Rust | `h10.rs` Sync `regs[0]>>6` → `>>5` | mapper `h10::write_masks_by_4203_and_syncs_unconditionally`（599/1） | GREEN-OK |
| R11 | Rust | `h10.rs` write 守卫 `!=0` → `==0` | mapper `h10::power_copies_stale_regs3_into_regs0_to_regs2`、`resync_runs_sync_without_touching_chr_or_mirror` 等（多红） | GREEN-OK |
| R12 | Rust | `dispatch.rs` `h09` 行 `create_h09` → `create_h08` | mapper `dispatch::create_dispatches_each_family_through_the_table`（599/1） | GREEN-OK |
| R13 | Rust/源扫描 | 桥 `constexpr HANDLER_P3G_M190_WRITE89 = 238` → `239` | mapper `p3g_handler_ids_match_between_the_bridge_and_the_rust_boards` + `every_bridge_handler_table_has_unique_non_reserved_ids`（598/2） | GREEN-OK |
| R14b | Rust/源扫描 | `ks7037.cpp` 追加真实 `static void Probe() { SetWriteHandler(0x8000, 0x9FFF, nullptr); }` | mapper `orig_h06_boards_are_rust_backed`（599/1）。注：早期 R14 仅注入注释 `// Sync` 存活——守卫先剥离 C++ 注释，属预期 | GREEN-OK |
| C1 | 桥 C++ | `PEC586Hack=(g_reg[0]&0x80)>>7` → `&0x40>>6` | 锚 `Passed 246 / Failed 12`（RUN_RC=1）。注：对 `mapper_p3g_migration_test` 跑时存活——该门禁为直接 ABI 测试，不触发 C++ 桥 thunk；`PEC586Hack`/`h=` 归锚覆盖 | 还原（最终全量重建+ctest 绿） |
| C3 | 桥 C++ | `kPec586BrTbl[0]` `0x00→0x04` | 锚 `Passed 223 / Failed 35`（RUN_RC=1） | 同上 |
| C4 | 桥 C++ | `P3GRustM186SwramRead` 返回值 `^ 0xFF` | 锚 `Passed 222 / Failed 36`（RUN_RC=1） | 同上 |
| C5 | 桥 C++ | `spec.prg_kb = ...` → `0`（512K 分支丢失） | 锚 `Passed 225 / Failed 33`（RUN_RC=1） | 同上 |
| C6 | 桥 C++ | `P3GRustM186Read` `case 0x4202: return 0x40` → `0x00` | 锚 `Passed 222 / Failed 36`（RUN_RC=1） | 同上 |

未做穷举：桥 `PEC586Read` 的 DB 掩码（`0xD8 → 0xD0`）与 SWRAM **写** thunk 未单独注入（锚 `rd_5000_reg4_*` / `w4400_swram0_*|rd_4400` 已覆盖对应行为面，C4 已证明 SWRAM cell 通路可被锚判红）。

---

## 六、遗留问题 / 风险（如实登记）

1. **审计 `--self-test` 5/6（M6 红）**：原因是 `PLAN_BASELINE` 仍是 P3-3A 锚期参照（unif_rust 100 / legacy 58 等），按派活纪律**未改**，由集成者统一 rebase；实测值为 unif 103/55、ines 155/80、init 221/120、registered_legacy_init 107、legacy_files 60、legacy_lines 14899。
2. **`unif.rs` 冻结断言上界 629 → 634**：新 sentinel 区间 630..659 启用所必需的最小抬升（本批占 633/634；worker A 的 630..632 也在此界内）；后续批次占用 635.. 时须再抬。
3. **`mapper_unif_table_test` 的 `matched` 保持 46、`unregistered_covered` 54→57**：`PEC-586` 的 `UNLPEC586Init` 虽在 `ines_bmap.h:313` 有 257 登记，但 `find_mapper_by_init` 未解析到（实测归入 unregistered），故三个新板全落 unregistered；未改该门禁语义，只改冻结数。
4. **H07 `REG` 为 `add_view(2, 8)`**（暴露 2 字节 / 容量 8 字节）：legacy `reg[4]` 落在 2 字节前缀外仍可存；对应 golden `REG:2` 与 `$5400` 步。savestate 快照 body 仍 16 字节 StrategyA（与 legacy 一致）。
5. **H09 `PREG` 4 字节确定性 cell**（后两字节 0）：复现 **Release** 冻结 `PREG:4:05ff0000`；Debug 配置该越界字节为 `05ff0200`（既有属性，不改）。
6. **H10 写守卫**：`(addr & 0x4203) != 0` 在 `$4200-$43FF` 窗口内恒真（bit14 恒置），代码原样保留以逐字对应 legacy。
7. **H06 KS7037/LH10 共用 handler 236**：两板写路径相同（legacy 共用 `UNLKS7037Write`）；方向内唯一、未超过表容量。
8. **H07 `PEC586Hack` 是进程全局**：桥写 thunk 内先写 reg → 再置全局 → 再 `apply_plan`；单板测试下与 legacy 等价（多板同进程无并发语义差异，同 legacy）。
9. **`bench_tolerance_test`（perf 标签）**：本机多路并行构建争抢时偶发失败（`do_build.ps1` 末尾的裸 `ctest` 会跑到它）；`ctest -LE perf` 下 102/102 全绿，非本批引入。
10. **未改 `an_unclaimed_board_is_a_bad_spec`**（`spec(99)` 归 worker A）；**未动 `mapper_load_test.cpp` / A1 名单**（A1 名单由集成者统一处理；本批无新增 `MapperEntryRegister` 块）。
11. **h06/h07 的新增 Rust 单测**（`ks7037_setmirrorw_pages_follow_regs_2_4_3_5`、`bs_table_maps_every_index_to_prg16_halves`）位于 `#[cfg(test)]`，不改变静态库行为；它们是为闭合 R2/R4 变异而补。
