# P3 第 3 批 · 迁移 worker B 交付（origH02 / origH03 / origH04 / origH05）

> worktree：detached `build/wt-3b-b`（基线 `2e24cb1`，无分支）· 构建目录 `<worktree>/build-agent`（`CARGO_TARGET_DIR=<worktree>/build-agent/cargo`，构建内 cargo 走 `build-agent/src/rust/target`）
> 交付提交：本文件同提交（detached，未 push、未建分支）
> 范围：`origH02`（iNES 35 + UNIF SSS-NROM-256=631）、`origH03`（iNES 15 + UNIF EDU2000=632）、`origH04`（iNES 162/163/164；UNIF FS304 共用 `UNLFS304_Init`→162）、`origH05`（iNES 112）迁到 Rust 后端。
> 验证：构建 **EXIT=0** · `ctest -LE perf` **102/102**（含锚 `mapper_b3b_anchor_test` 262/0 与迁移门禁 `mapper_p3f_migration_test` 695/0）· cargo mapper **602/0**（基线 547/0）· formats **171/0** · f11qa **185/0**（+ 集成 5/6/4）· license **EXIT=0** · `gen_unif_board_codes.py --check` **0 mismatch** · 变异 **14/14** 实跑闭环 · 锚与 golden **零改动**

---

## 一、族 ↔ 板 ↔ 模块映射

| 稳定键 | 族名（Rust 模块） | legacy 板文件 | iNES 板 | UNIF 板（板码） | Rust 实现 | C++ 桥 handler id（写 / 读） |
|---|---|---|---|---|---|---:|
| `origH02` | `h02` | `src/boards/sc-127.cpp`, `src/boards/famicombox.cpp` | 35 | `SSS-NROM-256` → **631** | `boards/h02.rs` | 232 / 233 / 240 / 241 |
| `origH03` | `h03` | `src/boards/15.cpp`, `src/boards/edu2000.cpp` | 15 | `EDU2000` → **632** | `boards/h03.rs` | 234 / 235 |
| `origH04` | `h04` | `src/boards/164.cpp` | 162, 163, 164 | `FS304` → **162**（共用 `UNLFS304_Init`） | `boards/h04.rs` | 236 / 237 / 238 / 242 |
| `origH05` | `h05` | `src/boards/112.cpp` | 112 | — | `boards/h05.rs` | 239 |

- 8 个板号：35、631、15、632、162、163、164、112；6 个 legacy 板文件；4 个 Rust 族模块；1 个 C++ 桥 `src/mapper_p3f_rust.{h,cpp}`。
- 入口：`fceu11::P3FRustInit(CartInfo *info, uint32_t board)`（`src/mapper_p3f_rust.h`）。
- legacy 板文件只剩 Init trampoline + 原 `MapperEntry` 注册块（`sc-127.cpp` 35 / `famicombox.cpp` 无注册块 / `15.cpp` 15 / `edu2000.cpp` 无注册块 / `164.cpp` 162+163+164 三条 / `112.cpp` 112）；所有 `Init` 符号与 loader 表（`ines_bmap.h` / `unif_bmap.h`）零改动。

---

## 二、handler id 与跨语言锁

- 桥内 `constexpr uint32_t`（`src/mapper_p3f_rust.cpp:80-90`）：
  `P3F_SC127_WRITE=232`、`P3F_SSSNROM_WRITE=233`、`P3F_M15_WRITE=234`、`P3F_EDU2000_WRITE=235`、`P3F_FS304_WRITE=236`、`P3F_M163_WRITE=237`、`P3F_M164_WRITE=238`、`P3F_M112_WRITE=239`、`P3F_SC127_PROT_READ=240`、`P3F_SSSNROM_READ=241`、`P3F_M163_READ=242`。
- 桥内 handler 表：`kReads[]`（3 个读 id：240/241/242）与 `kWrites[]`（8 个写 id：232..239）。
- 禁用 0：未使用；读表禁用 22：未使用（三读 id 240..242）；全表 ≤255（最大 242）。
- Rust 侧 `boards/h02.rs..h05.rs` 以同名 `pub const` 钉同值；各模块 `tests::bridge_handler_ids_match_this_module` 锁；迁移测试 `tests/f11qa/boards/mapper_p3f_migration_test.cpp` 里再写一份编号常量做第三重锁。

---

## 三、savestate cells / 能力表 / plan 摘要

| 板 | cells（注册顺序，长度字节） | Reset | HBlank | battery 存档 |
|---|---|---|---|---:|
| 35 | `WRAM(8192)`, `REGS(8)`, `CHRS(8)`, `IRQc(2)`, `IRQa(2)` | ✓ | ✓（`UNLSC127IRQ`） | — |
| 631 | `WRAM(16384)`, `REGS(8)` | ✓ | ✓（空 hook） | — |
| 15 | `WRAM(8192)`, `AREG(2)`, `DREG(1)` | ✓ | — | ✓ |
| 632 | `WRAM(32768)`, `REG(1)` | — | — | ✓ |
| 162 / 163 / 164 | `WRAM(8192)`, `STB(1)`, `TRG(1)`, `REGS(8)` | — | 163 ✓（`M163HB`） | ✓ |
| 112 | `WRAM(8192)`, `CMD(1)`, `MIRR(1)`, `BANK(1)`, `REGS(8)` | — | — | — |

能力表在桥内 `board_has_reset`（35/631/15）、`board_has_hb`（35/631/163）、`board_has_battery_save`（15/632/162/163/164）；Reset 只对 legacy Init 设置了 `info->Reset` 的板安装，GameStateRestore 全部安装。

各板 plan 形状（Rust `Plan`，C++ 侧 `mapper_rust_exec` 执行）：
- **35**：`power` = sync_m35（mirror、prg8×4、chr8、irq install）+ 窗口安装（`SC127_PROT_READ $5800`、CartBR/BW $6000-$7FFF、CartBR $8000-$FFFF、`SC127_WRITE $8000-$FFFF`）+ cheat_ram 8 页；写 `$8000-$8002/$9000-$9007/$D001/$C002/$C003/$C005` 后一律 sync_m35；HBlank 递减 `IRQc`、到 0 触发 `IrqBegin(FCEU_IQEXT)` 清 `IRQa`。
- **631**：`power` = sync_sss（setprg2r×3 $0800/$1000/$1800 WRAM、setprg8r $6000、prg16 ×2、chr8）+ 窗口安装（CartBR/BW $0800-$1FFF、`SSSNROM_READ/WRITE $5000-$5FFF`、$6000/$8000-$FFFF）+ cheat_ram 16 页；`REGS[7]=0xFF`；写处理器为空（读处理器 `P3fSssnromRead` 侧效清 `REGS[0]`）。
- **15**：`power`/`reset` 归位 `latchea=0x8000, latched=0` 并 sync_m15（mirror=`(latched>>6 &1)^1`；`latchea&3` 四 mode 的 prg8 四窗；chr8）；写 `$8000-$FFFF` 存 `latched/latchea` 后 sync；`CIRAM`/`CHRram` 由 `SetChrMappingWritable` 语义对齐。
- **632**：`power` = `SetMirror(MI_0=2)` + 窗口安装（CartBR/BW $6000-$7FFF、`EDU2000_WRITE $8000-$FFFF`）+ cheat_ram 32 页 + chr8 + setprg8r(0x10,$6000,0) + prg32；写 `$8000-$FFFF` 存 `REG` 后 sync（chr8、`setprg8r(0x10,$6000,(reg&0xC0)>>6)`、`setprg32(0x8000, reg&0x1F)`）。
- **162**：写 `$5000-$5FFF` → `REGS[(A>>8)&3]`，sync_162；**163**：`$5101` strobe 翻转 `TRG`、`$5100==6` 特判 `setprg32(3)`、`$5200/$5000/$5300/$5100` 写 REGS+sync，读处理器（`P3F_M163_READ`，id 242）按 legacy `ReadLow` 优先序返回；HBlank `M163HB` 以 `scanline()/scanline_ref()` 判 239/127 切 chr4 块；**164**：`$5000-$5FFF` 写 REGS+sync_shared，`REGS[1]=0xFF` 初值。
- **112**：`power`（无 sync）prg16 `$C000`=`!0`、`setprg8r(0x10,$6000,0)` + 窗口安装（CartBR $8000/$6000、CartBW $6000、`M112_WRITE $8000-$FFFF` + `$4020-$5FFF`）+ cheat_ram 8 页；精确地址写：`$E000` mirror、`$8000` `CMD=val&7`、`$A000` `REGS[cmd&7]=val`+sync、`$C000` `BANK`+sync；`sync_112` mirror=`MIRR^1`、prg8×2、chr2×2（`REGS[2/3]>>1`）、chr1×4（`BANK` 位拼 `REGS[4..7]`）。

---

## 四、新增文件（7 个 + 本交付文档）

| 文件 | 行数 | 内容 |
|---|---:|---|
| `src/rust/crates/fceux11-mapper/src/boards/h02.rs` | 748 | origH02 状态机（35/631）+ 单测 + 跨语言 id 锁 |
| `src/rust/crates/fceux11-mapper/src/boards/h03.rs` | 688 | origH03（15/632） |
| `src/rust/crates/fceux11-mapper/src/boards/h04.rs` | 828 | origH04（162/163/164 + HBlank） |
| `src/rust/crates/fceux11-mapper/src/boards/h05.rs` | 564 | origH05（112） |
| `src/mapper_p3f_rust.h` | 41 | `fceu11::P3FRustInit(CartInfo*, uint32_t board)` |
| `src/mapper_p3f_rust.cpp` | 358 | 唯一 C ABI 调用点：cells 注册、MemoryRand 复刻、`kReads[]`/`kWrites[]` thunk 表、HBlank 转发、Power/Reset/Close/StateRestore phase |
| `tests/f11qa/boards/mapper_p3f_migration_test.cpp` | 1269 | 迁移门禁：8 个板函数（`test_sc127` / `test_famicombox` / `test_m15` / `test_edu2000` / `test_fs304` / `test_m163` / `test_m164` / `test_m112`；m112 另含 power preservation 段），**695 条 check**（cells/begin/power/write/reset/resync/event/snapshot 逐 op 比对） |
| `docs/plans/agent/P3-3B-B.md` | 本文件 | 交付文档 |

---

## 五、共享文件精确增量（逐文件）

| 文件 | 增量 | 说明 |
|---|---|---|
| `src/rust/crates/fceux11-mapper/src/boards/mod.rs` | +4 行 | `pub mod h02; .. h05;` |
| `src/rust/crates/fceux11-mapper/src/dispatch.rs` | +308 / −? | 4 个 `impl MapperBoard for H02..H05`（reset/event/snapshot 分发）+ `create_h02..h05` + `FAMILIES` 尾 4 行（`h02..h05`）+ names 4 个 + `owns_board` 按 name 查表断言 + `create_dispatches` 测试覆盖 +4 |
| `src/rust/crates/fceux11-mapper/src/lib.rs` | +225 行 | 两条名单（`only_the_bridge_files_call_the_mapper_c_abi` :217、`the_family_bridges_use_the_shared_template` :726）各 +1 项 `src/mapper_p3f_rust.cpp`；新增 4 条守卫测试 `orig_h02_boards_are_rust_backed`(:2377) / `orig_h03`(:2443) / `orig_h04`(:2497) / `orig_h05`(:2553) |
| `src/rust/crates/fceux11-formats/src/unif.rs` | 26 行变更 | `SC-127`→35、`SSS-NROM-256`→631、`EDU2000`→632、`FS304`→162（原 `-1`）；`UNIF_RUST_BOARD_COUNT` 100→104；断言 `covered==104` / `len()-covered==54`；**上界放宽 `b.board_code <= 629` → `<= 659`**（附注释）；spot-check +4 条（35/631/632/162） |
| `tests/f11qa/boards/mapper_unif_table_test.cpp` | 8 行变更 | `matched 46→48`、`unregistered_covered 54→56`、`covered 100→104`、`legacy 58→54` |
| `tests/CMakeLists.txt` | +13 行 | 注册 `fceux11_mapper_p3f_migration_test` + `add_test(mapper_p3f_migration_test ...)`（b3d 锚块之后、PATH 块之前） |
| `src/CMakeLists.txt` | +1 行 | 源列表 + `mapper_p3f_rust.cpp`（p3c 行之后） |
| `scripts/mapper_audit/mapper_legacy_audit.py` | +1 行 | `RUST_IMPL_FILES` + `"src/mapper_p3f_rust.cpp",`；**`PLAN_BASELINE` 未动** |
| `src/boards/sc-127.cpp` / `famicombox.cpp` / `15.cpp` / `edu2000.cpp` / `164.cpp` / `112.cpp` | 重写为 trampoline | 仅保留 Init 转发 + 原 `MapperEntry` 注册块 |

---

## 六、门禁读数（最终树实测）

| 门禁 | 读数 |
|---|---|
| 全量构建（`cmake --build build-agent -j 2`，变更后 1192 步） | **EXIT=0** |
| 增量重建（还原后 `--target fceux11_mapper_b3b_anchor_test` 7 步 / `--target fceux11_mapper_p3f_migration_test` 6 步） | **EXIT=0** |
| `ctest --test-dir build-agent -LE perf -j 2` | **102/102 passed, 0 failed**（87.71s，CTEST_EXIT=0；含 #52 `mapper_unif_table_test` Passed · #100 `mapper_b3b_anchor_test` Passed · #103 `mapper_p3f_migration_test` Passed） |
| 锚测试（非 capture 复跑，golden 零改动） | **262/0**（249 步 + 13 结构断言） |
| 迁移门禁 `mapper_p3f_migration_test` | **695/0** |
| `cargo test -p fceux11-mapper --lib` | **602 passed; 0 failed**（基线 547/0 → +55） |
| `cargo test -p fceux11-formats --lib` | **171 passed; 0 failed** |
| `cargo test -p f11qa` | **185/0**（lib）+ 集成 config_store 5 / pixbuf_pool 6 / state_facade 4 全绿 |
| `scripts/license_headers/check.py` | scanned **708** / allowed 58 / **EXIT=0** |
| `gen_unif_board_codes.py --check` | checked 158 names, rust-covered **104**, **mismatches 0**（EXIT=0） |
| `mapper_legacy_audit.py --self-test` | M1/M1b/M2/M3/M4/M4b/M5 **PASS**；**M6 FAIL**（`PLAN_BASELINE` 冻结禁改 ⇒ 待集成者 rebase，实测新计数见 §八.6；退出码 1） |

---

## 七、变异清单（14/14 实跑「注入 → 红 → 按字节还原 → 绿」）

> M1–M9 为 Rust/脚本侧（跑 cargo 对应测试 / Python），C1 为 C++ 桥（跑锚测试），C2–C5 为迁移门禁（重建 Rust 静库后跑 C++ `mapper_p3f_migration_test`）。每条均已还原并复跑确认变绿。

| # | 注入点 | 红读数（测试 / 断言位置） | 还原后 |
|---|---|---|---:|
| M1 | `boards/h02.rs` `P3F_SC127_WRITE=232`→`233` | `boards::h02::tests::bridge_handler_ids_match_this_module` FAILED（h02.rs:799） | 602/0 |
| M2 | `boards/h02.rs` `sync_m35` `(self.reg(3) ^ 1)`→`self.reg(3)` | `write_35_registers_chr_irq_and_always_syncs` FAILED（h02.rs:654） | 602/0 |
| M3 | `boards/h03.rs` `const MI_0: u32 = 2`→`3`（先把测试期望从 `MI_0` 改字面量 `2` 破自反） | `power_edu_sets_mi_0_and_the_four_windows` FAILED（h03.rs:628，left `ms=3` vs right `ms=2`） | 602/0 |
| M4 | `boards/h04.rs` HBlank `else if b == 127`→`126` | `hblank_163_selects_chr4_pages_by_scanline_ref` FAILED（h04.rs:707） | 602/0 |
| M5 | `boards/h05.rs` `self.set_cmd(val & 7)`→`val & 3` | `write_112_register_select_and_chr_bits`（h05.rs:493）+ `resync_replays_sync_and_reset_is_empty`（h05.rs:573）FAILED | 602/0 |
| M6 | `crates/fceux11-mapper/src/lib.rs` 删名单行 `"src/mapper_p3f_rust.cpp".to_string(),` | `only_the_bridge_files_call_the_mapper_c_abi` FAILED（lib.rs:198） | 602/0 |
| M7 | `src/boards/sc-127.cpp` `P3FRustInit(info, 35)`→`36` | `orig_h02_boards_are_rust_backed` FAILED（lib.rs:2389） | 602/0 |
| M8 | `formats/src/unif.rs` `SSS-NROM-256` `board_code: 631`→`630` | formats `test_board_codes_have_their_expected_values` FAILED（unif.rs:1431）+ `gen_unif_board_codes.py --check` 1 mismatch | 171/0；check 0 |
| M9 | `formats/src/unif.rs` `FS304` `board_code: 162`→`164` | formats 同上 FAILED + `gen_unif_board_codes.py --check` 1 mismatch | 171/0；check 0 |
| C1 | `src/mapper_p3f_rust.cpp` `P3fSssnromRead` case 2 `return 0xC0`→`0xC1` | 锚测试 **239/262**（23 fails，全部 h02_famicombox 快照 `r=c0,..`→`c1,..`）→ 还原重建后 **262/0** | 262/0 |
| C2 | `boards/h03.rs` `sync_m15` `(latched >> 6) & 1`→`>> 7` | 迁移测试 **693/695**（2 fails：H03/M15 `setmirror` ×2）→ 还原后 **695/0** | 695/0 |
| C3 | `boards/h04.rs` 162 `(addr >> 8) & 3`→`& 1` | 迁移测试 **686/695**（9 fails：H04/FS304 `REGS[3]`/`setprg32`）→ 还原后 **695/0** | 695/0 |
| C4 | `boards/h02.rs` 631 Power `set_reg(7, 0xFF)`→`0xFE` | 迁移测试 **693/695**（2 fails：H02/SSS-NROM-256 `REGS[7]`）→ 还原后 **695/0** | 695/0 |
| C5 | `boards/h05.rs` `sync_112` `(self.mirror() ^ 1)`→`self.mirror()` | 迁移测试 **689/695**（6 fails：H05/M112 `setmirror` 含 resync）→ 还原后 **695/0** | 695/0 |

**变异 ↔ 迁移测试函数覆盖**：`test_sc127`←M2/M1（单元）+ 锚；`test_famicombox`←C4；`test_m15`←C2；`test_edu2000`←M3；`test_fs304`←C3；`test_m163`←M4；`test_m164`←C3 同族/构型；`test_m112`←C5/M5。还原后源码逐字节恢复（已 `Select-String` 逐点复核注入行回到原值）。

---

## 八、遗留问题 / 偏差 / 说明

1. **FS304 板码取 162（派活基线 §3.4 写 164）**：`164.cpp` 里 `MapperEntry{162,"",&UNLFS304_Init}` ⇒ FS304 与 iNES 162 共用同一个 Init；`mapper_unif_table_test.cpp` 断言 `board_code == registry mapper_number`，`gen_unif_board_codes.py` 从 trampoline 取码；取 164 会使 Python `--check` 报 mismatch 且与 iNES 164（`Mapper164_Init`）冲突。已在 `unif.rs` spot-check 钉 `FS304→162`。**需集成者知晓/在计划中改口径**。
2. **`unif.rs` 板码上界 `<= 629` → `<= 659`**：UNIF-only 哨兵 631（SSS-NROM-256）/632（EDU2000）超出旧上界；659 为 §3.4 上限，已附注释说明。
3. **631 Power 的第二次 `FCEU_MemoryRand`**：legacy `SSSNROMPower` 上电对 WRAM 再做一次随机填充；桥 `P3FRustPower` 对 board 631 复刻同序调用（其余板一次）。`P3FRustInit` 起始调用 `g_hooks.release()`（F15 先例）清残留钩子。
4. **163 的 bus_value 与 HBlank 参数**：`P3fM163Write` 以 `cpu_instance().scanline_ref() < 128` 作 bus_value；HBlank 事件转发 `scanline()` / `scanline_ref()`（`M163HB` 语义）。
5. **`mapper_legacy_audit.py --self-test` M6 FAIL（预期，非缺陷）**：`PLAN_BASELINE` 被派活冻结（禁止改），实测新计数应 rebase 为：`ines_rust 157`、`ines_legacy 78`、`unif_rust 104`、`unif_legacy 54`、`init_rust 223`、`init_legacy 118`、`registered_legacy_init 105`、`unregistered_legacy_init 13`、`legacy_files_registered 59`、`legacy_lines_registered 14694`（总数 `ines_total 235` / `unif_total 158` / `init_total 341` 一致）。其余 M1–M5 全 PASS。
6. **基线 ctest 未跑（偏差登记）**：改动前基线全量构建在 1348/1416 步被后台 bash 3000s 超时终止（全部 `src/` 对象与库、6 个 legacy 板 obj 已完成，剩 68 个 tests 链接未完成），因此没有「改动前 101/101」读数；已按「基线锚 262/0 + 改动后全量构建 EXIT=0 + 102/102」交付。
7. **生成头 `src/rust/fceux11_rust.h`（未入库）**：其副产物由根 `src/rust/build.rs` 无条件重写（内容恒定 = SHA256 `FF2E073B…`），每次 cargo 构建都会刷新 mtime，导致 CMake 侧 ~726 个 C++ TU 重编译（约 25–30 分钟）。变异验证期间用「手动 `cargo build`（同 CMake 参数：`--release --features direct-adapter,gba`、`CARGO_TARGET_DIR=build-agent/src/rust/target`）→ 校验 SHA256 不变 → 恢复头 mtime → `cmake --build`」把每轮变异重建压到 6–7 步（仅链接 `fceux11_drivers_qt` + 测试 exe）。最终头内容/时间戳与全量构建一致（内容哈希已复核）。
8. **golden 与锚探针零改动**：`tests/fixtures/golden_origH02..H05_fingerprint.txt` 未动、未设 `FCEUX11_MAPPER_B3B_CAPTURE`、锚测试/探针未改；锚 262/0 复跑一致。
9. **M3 自反修正（测试自身）**：`h03.rs` 的 `power_edu_sets_mi_0_and_the_four_windows` 原先期望用同一常量 `MI_0`，改常量不会变红；已把期望改成字面量 `2`（`MI_0` 的 `cart_class.h` 值），M3 才真正被锁住。
10. **未改任何集成者独占文件**：未动 `plan.rs`、`src/rust/build.rs`、`src/mapper_rust_exec.cpp`、`dispatch.rs` 的 `an_unclaimed_board_is_a_bad_spec`、`mapper_load_test.cpp`、`tests.json`、`runner/mapper_cases/`、`ffi.rs`、`mapper_rust_bridge.*`、版本号、`CHANGELOG.md`、`AGENTS.md`、主计划、协议、派活基线（`docs/plans/FCEUX11-mapper…-2027-01-01.md` 未纳入本提交）。
