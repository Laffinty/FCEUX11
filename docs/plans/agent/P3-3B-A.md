# P3 batch 3 worker A — 迁移交付（origH01）

> 状态：已交付（detached commit，未 push / 未建分支）
> 基线：`docs/plans/FCEUX11-mapper全量Rust迁移-P3-3B-迁移派活基线-2027-01-01.md` r2
> worktree：`build/wt-3b-a`（detached HEAD @ `2e24cb1`）

## 一、族 ↔ 板映射

| 稳定键 | 族 | legacy 文件 | 板面 | Rust 板码 |
|---|---|---|---|---|
| origH01 | `h01` | `src/boards/34.cpp` | iNES 34 (NINA-001) | 34 |
| | | `src/boards/82.cpp` | iNES 82 (TAITO X1-017) | 82 |
| | | `src/boards/99.cpp` | iNES 99 | 99 |
| | | `src/boards/lh32.cpp` | iNES 125 / UNIF `LH32` | 125（共用） |
| | | `src/boards/156.cpp` | iNES 156 | 156 |
| | | `src/boards/177.cpp` | iNES 177 | 177 |
| | | `src/boards/246.cpp` | iNES 246 | 246 |
| | | `src/boards/ks7012.cpp` | UNIF `KS7012`（仅 UNIF，无注册块） | **630**（新 sentinel） |

8 个 legacy 文件均已裁剪为 trampoline（保留 GPL 头 / 既有 include / 既有 `MapperEntryRegister`（34/82/99/lh32/156/177）/ 公共 Init 符号名；`246.cpp` 与 `ks7012.cpp` 原本就没有注册块，**未自行新增**）。文件内不再出现 `Sync` / `AddExState` / `StateRegs` / `info->Power` / `info->Reset` / `GameStateRestore` / `SetReadHandler` / `SetWriteHandler`。

## 二、族资源（集成者已裁决，逐字照用）

### 2.1 文件

| 文件 | 角色 |
|---|---|
| `src/rust/crates/fceux11-mapper/src/boards/h01.rs` | 族状态机（`Kind` 8 档、`owns_board`/`kind_for`/`cell_defs`、`H01`、17 条锁测试） |
| `src/mapper_p3e_rust.h` | 桥声明：`fceu11::P3ERustInit(CartInfo*, uint32_t board)` / `P3ERustPower` / `P3ERustReset` / `P3ERustClose` / `P3ERustStateRestore` |
| `src/mapper_p3e_rust.cpp` | 桥实现：`constexpr` handler id、`kWrites[]` 表（读 handler 全为容器的 `CartBR`(0)，故无 `kReads[]`）、W RAM cell 注册 + `FCEU_MemoryRand` 重放、`$4016` 旧写 handler 捕获 |
| `tests/f11qa/boards/mapper_p3e_migration_test.cpp` | 迁移门禁（腿 1 冻结指纹逐字比对 + 腿 2 直连 Rust C ABI 断言） |

### 2.2 handler id（桥 `constexpr` 与 Rust 同名同值，232..=239）

| 板 | 常量 | id | 窗口 |
|---|---|---|---|
| 34 | `H01_M34_WRITE_ID` | 232 | `$7FFD-$FFFF` |
| 82 | `H01_M82_WRITE_ID` | 233 | `$7EF0-$7EFC` |
| 99 | `H01_M99_WRITE_ID` | 234 | `$4016` |
| 125 | `H01_M125_WRITE_ID` | 235 | `$6000` |
| 156 | `H01_M156_WRITE_ID` | 236 | `$C000-$CFFF` |
| 177 | `H01_M177_WRITE_ID` | 237 | `$8000-$FFFF` |
| 246 | `H01_M246_WRITE_ID` | 238 | `$6000-$67FF` |
| KS7012 | `H01_KS7012_WRITE_ID` | 239 | `$8000-$FFFF` |

未进 `plan.rs` / `build.rs` / `mapper_rust_exec.cpp` / 生成头 `#define`（实测不需要：`mapper_rust_exec` 通过 `kWrites[]` 表派发，桥内 `constexpr` 足够）。

### 2.3 cell 布局（与 `mapper_b3a_anchor_probe.h` 的 `state_chunks` 一致，WRAM 为 cell 0）

| 板 | cells（tag:len） |
|---|---|
| 34 | WRAM:8192, REGS:3 |
| 82 | WRAM:8192, REGS:9, CTRL:1 |
| 99 | WRAM:8192, LATC:1 |
| 125 | WRAM:8192, REG:1 |
| 156 | WRAM:8192, PREG:1, CRGL:8, CRGH:8, MIRR:1 |
| 177 | WRAM:8192, REG:1 |
| 246 | WRAM:2048, REGS:8 |
| KS7012 | WRAM:8192, REGS:1 |

### 2.4 plan 概要

- `begin()`：1 op — op 22 `setup_prg_mapping(0x10, mem_cell(0), wram_len, ram=true)`（复刻 `SetupCartPRGMapping(0x10, WRAM, WRAMSIZE, 1)`）。
- `power()`：各板默认寄存器 → Sync → 窗口安装 → 末尾 op 13 `CheatRam(mem_cell(0), 0, wram_len>>10, 0x6000)`。plan 长度：34=9 / 82=16 / 99=8 / 125=10 / 156=16 / 177=9 / 246=14 / KS7012=8。
- `write()`：各板 `MxxWrite` → 改寄存器 → Sync。99 的 `$4016` thunk 在 forward 之后调用 power 时捕获的旧 handler（等价 legacy `old4016(A,V)`）。
- `reset()`：只有 156（零化寄存器，**不发 op**，legacy `M156Reset` 不 Sync）与 KS7012（`reg=~0` + Sync 3 op）有 plan；其余 0 op。
- `resync()`（`GameStateRestore`）：各板一次 Sync。
- 156 的 `mirrisused` 是运行时字段（legacy 文件级静态、不在 StateRegs）→ 不是 cell，Reset 清零。
- 246 用既有 op 27 `SetPrg2r(0x10, 0x6800, 0)`，**未新增 op**。
- 每板 `info->Close = P3ERustClose`（空操作）；仅 156 / 630 设 `info->Reset`；全部 8 板设 `GameStateRestore`；电池：`info->battery && board ∈ {82,177,246}` → `addSaveGameBuf`（逐字对应 legacy，34/99/125/156/630 无 battery 分支）。

## 三、共享文件精确增量

| 文件 | 增量 |
|---|---|
| `src/rust/crates/fceux11-mapper/src/boards/mod.rs` | +1 行 `pub mod h01;`（f49 与 latch 之间，字母序） |
| `src/rust/crates/fceux11-mapper/src/dispatch.rs` | `use crate::boards::h01::H01;`；`impl MapperBoard for H01`（F49 impl 之后）；`create_h01`（`create_f49` 之后）；`FAMILIES` 表尾 +1 行；`the_table_registers_the_families_in_order` 的 names vec 尾 + `"h01"` 并按 **name 查找**（不写死索引）断言 owns {34,82,99,125,156,177,246,630} 且 !owns {0,2,26,33,58,629,631}；`an_unclaimed_board_is_a_bad_spec` 的 `spec(99)` → `spec(26)`（26 已被同文件 `vrc6` 断言钉为无族认领，且不在本批任何 worker 范围） |
| `src/rust/crates/fceux11-mapper/src/lib.rs` | `only_the_bridge_files_call_the_mapper_c_abi` 名单 + `"src/mapper_p3e_rust.cpp"`（p3d 之后）；`the_family_bridges_use_the_shared_template` 名单尾 + `"src/mapper_p3e_rust.cpp"`；新增守卫测试 `orig_h01_boards_are_rust_backed`（8 个 trampoline 三元组 + 8 个 forbiddens + 桥 needle 表，含 `kWrites[]`） |
| `src/CMakeLists.txt` | +1 行 `mapper_p3e_rust.cpp`（p3c 行之后） |
| `scripts/mapper_audit/mapper_legacy_audit.py` | `RUST_IMPL_FILES` +1 行 `"src/mapper_p3e_rust.cpp"`（`PLAN_BASELINE` **未动**） |
| `src/rust/crates/fceux11-formats/src/unif.rs` | `KS7012` `board_code -1→630`；`LH32` `-1→125`；`UNIF_RUST_BOARD_COUNT 100→102`（含注释）；冻结断言 `covered==102`、`legacy==56`；`board_code <= 629` → `<= 630`；spot-check 测试 + `LH32==125` / `KS7012==630` |
| `tests/f11qa/boards/mapper_unif_table_test.cpp` | `matched 46→47`、`unregistered_covered 54→55`、`covered 100→102`、`legacy 58→56`（+ 2 处注释字符串） |
| `tests/CMakeLists.txt` | `mapper_b3d_anchor_test` 块之后、PATH 注入块之前追加 `fceux11_mapper_p3e_migration_test` 目标与 `add_test` |

未触碰：`plan.rs` / `src/rust/build.rs` / `mapper_rust_exec.cpp` / `ffi.rs` / `mapper_rust_bridge.*` / `mapper_load_test.cpp` / `tests.json` / `runner/mapper_cases/` / `tests/f11qa/boards/unif_load_test.cpp` / `tests/fixtures/golden_origH01_fingerprint.txt`（零改动）/ 版本号 / CHANGELOG / AGENTS.md / 主计划 / 协议 / 派活基线 / 其它 worker 文件。

## 四、门禁读数（实测）

| 门禁 | 读数 |
|---|---|
| 构建（`cmake --build build-agent -j 2`，含 cargo release） | **EXIT=0**（1390 步增量 + 108 步重链接两次均成功） |
| `ctest --test-dir build-agent -LE perf` | **102/102 全部通过**（`100% tests passed, 0 tests failed out of 102`，396.45 s） |
| 其中 `mapper_b3a_anchor_test` | **Passed**（`golden_origH01_fingerprint.txt` 逐字通过，零重捕获） |
| 其中 `mapper_p3e_migration_test`（新） | **Passed**（477 项断言：腿 1 冻结指纹 + 腿 2 直连 ABI） |
| 其中 `mapper_unif_table_test` | **Passed**（frozen 102/56/47/55） |
| `cargo test -p fceux11-mapper --lib` | **564 passed / 1 failed**（基线 547/0；总数 547→565 = 新增 `h01.rs` 17 条 + `lib.rs` 守卫 1 条；**唯一红项是集成者独占的 `ffi.rs` 既有测试，见 §六 阻塞 1**） |
| `cargo test -p fceux11-formats --lib` | **171 passed / 0 failed** |
| `cargo test -p f11qa` | **lib 185/0**（+ 集成测试 5/0、6/0、4/0 全绿） |
| `scripts/license_headers/check.py` | **EXIT=0**（scanned 708 / allowed 58） |
| `gen_unif_board_codes.py --check` | **0 mismatch**（`checked 158 names, rust-covered 102, mismatches 0`） |
| `mapper_legacy_audit.py --self-test` | **5/6**；唯一 FAIL 为 **M6 与 `PLAN_BASELINE` 不一致**，且**差值与本迁移逐字吻合**（派活基线禁止本 worker 改 `PLAN_BASELINE`，由集成者 rebase）：ines_rust 151→**158**（+7）、ines_legacy 84→**77**（−7）、unif_rust 100→**102**（+2）、unif_legacy 58→**56**（−2）、init_rust 215→**223**（+8）、init_legacy 126→**118**（−8）、registered_legacy_init 113→**105**（−8）、legacy_files_registered 65→**57**（−8）、legacy_lines_registered 15506→**14716**（−790）。其余 5 条（M1×3 / M2 / M3 / M4 / M4b / M5）全 PASS |

## 五、变异测试（实跑：注入 → 红 → 按字节还原 → 绿）

所有变异均实跑并已逐字节还原（源文件复核：`h01.rs` MIRROR_MI0=2 与 `M34` regs0 均在位；桥 `H01_KS7012_WRITE_ID = 239`；lib.rs 含 `"src/mapper_p3e_rust.cpp"`；fixture 行 `m=00110f` 已还原）。还原后复跑：mapper **564 passed**（同基线唯一 ffi 红项）、formats **171/0**、三项 ctest **3/3 Passed**。

| # | 注入点 | 红点（实测） | 还原后 |
|---|---|---|---|
| M1 | `h01.rs` M34 Sync `setprg32(0x8000, regs0)` → `regs1` | `cargo test mapper`: `m34_write_decodes_the_three_addresses_and_the_upper_window` FAILED（563/2） | 绿（564/1，红项仅 ffi） |
| M2 | `h01.rs` M82 Sync `regs[0] >> 1` → `regs[0]` | `m82_sync_swaps_chr_windows_and_masks_ctrl` FAILED（563/2） | 绿 |
| M3 | `h01.rs` M99 Sync `(latch>>2)&1` → `(latch>>3)&1` | `m99_write_latches_and_maps_like_legacy` FAILED（563/2） | 绿 |
| M4 | `h01.rs` M125 Sync `setprg8(0x8000, !3)` → `!1` | `m125_sync_maps_prg8_windows_and_chr8_zero` FAILED（563/2） | 绿 |
| M5 | `h01.rs` M156 `mirrisused==0` 分支 `MIRROR_MI0(2)` → `0` | `m156_registers_chr_pairs_and_mirror_use_flag` + `m156_reset_zeroes_registers_without_emitting_a_sync` FAILED（562/3）。**同一注入点在 C++ 门禁的真实红**：迁移前首轮门禁 156 场景 21 项失败，`fixture m=00000f` vs `live m=00110f`（即 MI_0 被写成 MI_H 的真实缺陷），修复后 156 全 39 步过 | 绿 |
| M6 | `h01.rs` M177 Sync `(reg & 0x20) >> 5` → `(reg & 0x40) >> 6` | `m177_masks_the_prg_bank_and_mirror` FAILED（563/2） | 绿 |
| M7 | `h01.rs` M246 Sync op 27 `SetPrg2r` → `SetPrg8r` | `m246_uses_op27_and_only_maps_the_6800_slice` FAILED（563/2） | 绿 |
| M8 | `h01.rs` KS7012 `reset_into` `reg=~0` → `0` | `ks7012_fixed_address_writes_and_reset` FAILED（563/2） | 绿 |
| M9 | 桥 `src/mapper_p3e_rust.cpp` `H01_KS7012_WRITE_ID = 239` → `238`（重复号） | `h01::tests::handler_ids_are_unique_in_range_and_match_the_bridge` + `every_bridge_handler_table_has_unique_non_reserved_ids` FAILED（562/3） | 绿 |
| M10 | `lib.rs` `only_the_bridge_files_call_the_mapper_c_abi` 名单删 `"src/mapper_p3e_rust.cpp"` | `only_the_bridge_files_call_the_mapper_c_abi` FAILED（0/1） | 绿（已补回该行） |
| M11 | `src/boards/34.cpp` trampoline `P3ERustInit(info, 34)` → `82` | `orig_h01_boards_are_rust_backed` FAILED（0/1） | 绿 |
| M12 | `dispatch.rs` FAMILIES 行 `name: "h01"` → `"h01x"` | `dispatch::tests::the_table_registers_the_families_in_order` FAILED（0/1） | 绿 |
| M13 | `unif.rs` `KS7012 board_code 630` → `-1` | `formats`: `test_board_codes_have_their_expected_values` + `test_board_table_counts_and_coverage_are_frozen` FAILED（169/2） | 绿（171/0） |
| M14 | `unif.rs` `UNIF_RUST_BOARD_COUNT 102` → `101` | `formats`: `test_board_table_counts_and_coverage_are_frozen` FAILED（170/1） | 绿（171/0） |
| M15 | 冻结指纹 `golden_origH01_fingerprint.txt` 单行 `m=00110f` → `m=01010f`（156 `wc014_mirr1`） | `mapper_p3e_migration_test`（C++）：`FAIL: 156_wc014_mirr1 snapshot matches the frozen fixture`，Passed 476 / Failed 1；同文件同时驱动 `mapper_b3a_anchor_test`（同一 fixture） | 还原 `m=00110f`，复跑 3/3 Passed |

覆盖关系：每条新断言组至少 1 个变异体——h01.rs 各板 Sync/Write/Reset（M1–M8）、跨语言 handler id 锁（M9）、lib.rs 名单与守卫（M10/M11）、dispatch 表与 owns（M12）、unif 表与冻结计数（M13/M14）、C++ 迁移门禁腿 1 指纹比对（M15；M5 的真实首轮即腿 1+腿 2 端到端红）。

## 六、阻塞 / 遗留问题

1. **阻塞（需集成者修 1 行，该文件属集成者独占，本 worker 按派活基线 §「禁止触碰（集成者独占）」不得改）**：
   `src/rust/crates/fceux11-mapper/src/ffi.rs:1561-1567` 的既有测试
   `create_leaves_the_out_struct_zeroed_on_failure` 用 `s.board = 99;` 当「未认领板」并断言 `BadSpec`。
   99 自本迁移起归 `h01` 认领（`owns_board(99) == true` ⇒ `create` 返回 0，不是 −2），该测试因此红（`cargo test -p fceux11-mapper --lib` 唯一红项，564 passed / 1 failed）。
   最小修复（与 `dispatch.rs` 的同类修复一致）：把该测试的 `s.board = 99;` 换成另一个确实无族认领的板号，例如 `s.board = 26;`（26 已被 `dispatch.rs` 的 vrc6 断言钉为无族认领）。
2. `mapper_legacy_audit.py --self-test` 为 5/6：**M6 与 `PLAN_BASELINE` 不一致属于预期**（本迁移使实测计数按 §四 所列逐项变化；派活基线要求 `PLAN_BASELINE` 由集成者 rebase，本 worker 未动）。集成者 rebase 后应回到 6/6。
3. `246.cpp` 原本没有 `MapperEntryRegister` 块，且 246 在 `mapper_load_test.cpp` 的 A1 名单内 ⇒ 按派活基线「不要自行新增注册块」，未动；A1 名单由集成者统一处理。
4. `tests/f11qa/boards/unif_load_test.cpp` 按派活基线「只报告、不改」，本交付未动。
5. 其它观察（非本 worker 范围，仅登记）：
   - `mapper_legacy_audit.py` 全量跑退出码 2 属既有登记项，未跑全量（只跑 `--self-test`）。
   - 构建目录内的 `vcpkg_installed` 是在 worktree 内建的 junction 指向仓库根的 `vcpkg_installed`（`.gitignore` 忽略，未入库）。
6. 迁移期间发现并修复的真实行为缺陷（已落锁）：156 的 `mirrisused == 0` 分支 legacy 调 `setmirror(MI_0)`，而 `MI_0 = MirrorMode::Mode0 = 2`（**不是 0**，0 是 `MI_H`）；首版写成 0 导致冻结指纹 156 场景 21 步不符（`m=00000f` vs `m=00110f`）。已改为 `MIRROR_MI0 = 2`（含 `h01.rs` 常量与两处 Rust 测试、C++ 迁移测试断言），156 场景 39 步逐字通过。

## 七、提交

- detached commit（不 push、不建分支），仅包含本 worker 的文件；派活基线文档（untracked）未入库。
- 提交信息含：族/板面、锚来源（`golden_origH01_fingerprint.txt` 零改动）、门禁读数、变异体数量（15）。
