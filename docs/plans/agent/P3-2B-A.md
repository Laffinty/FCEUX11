# P3-2B-A 交付文档（origF02 / origF06 / origF07）

> 角色：Worker（P3 第 2 批 · 迁移 worker A）
> 工作树：`build/wt-p3a`（detached worktree，基于 `81a4f9f`，无分支）
> 提交：① `221c6b9` origF02 · ② `64f186f` origF06 · ③ 本提交（origF07 / KS7013B + 本交付文档）
> 稳定键：`origF02` · `origF06` · `origF07`
> 依据：协议 r4（§四 交付物格式）+ 第 2 批执行基线（§四 迁移出口）

---

## 一、需求清单

| 需要 | 值 | 用途 |
|---|---|---|
| 新 op kind | **无**（复用既有 1..26） | 三族只用 SetPrg16/32/Prg8、SetChr4/Chr8/Chr2/Chr1、SetMirror、SetChrMappingWritable(15)、InstallRead/Write |
| 新 handler id | **origF02：147–154**（8 个 write）· **origF06：169–183**（15 个：169/177/178 为 read，其余 write）· **origF07：184–185**（2 个 write） | 预分配 id 原样使用；C 宏 `FCEUX11_MAPPER_HANDLER_F0{2,6,7}_*`；读统一 CartBR id 0 |
| 板码 board code | origF02：151/166/167/206/226/233/230/244/354（iNES）+ 600（BMC 12-in-1，UNIF-only）；origF06：175/193/221/232/234（iNES）+ 601(AC08)/602(BMC64in1nr / UNIF 64in1NoRepeat)/603(KS7010)，UNIF `N625092` → 221；origF07：604（UNIF KS7013B） | 预分配 sentinel 600–604 原样使用 |
| UNIF 表 | `unif.rs`：`12-IN-1`→600、`42in1ResetSwitch`→226、`N625092`→221、`AC08`→601、`64in1NoRepeat`→602、`KS7010`→603、`KS7013B`→604；`UNIF_RUST_BOARD_COUNT` 67 → **74**；测试 74/84；上限断言 `<= 629` | `gen_unif_board_codes.py --check` 0 mismatch |
| byte-diff case | **无新增**（`mapper_cases/` 不变） | 三族走族级冻结指纹 golden |
| A1 名单 | **不改**（226 保留注册；其余板注册状态不变） | 迁移不改变注册状态，集成者合并时复核 |
| 新测试 | `tests/f11qa/boards/mapper_p3a_migration_test.cpp`（新，直接 Rust ABI 断言 **346** 条，含 `abi_check_f02` / `abi_check_f06` / `abi_check_f07`）；`tests/f11qa/boards/mapper_unif_table_test.cpp` 更新（matched 45 / unregistered 29，covered 74，legacy 84） | 直接 ABI 门禁 + UNIF 表锁 |
| Rust 单测 | `boards/f02.rs` **13** 条 + `boards/f06.rs` **11** 条 + `boards/f07.rs` **5** 条（含 owns/BadSpec/cells/power/write/reset/resync/snapshot）；cargo mapper 340 → **375**；formats **171** | 逐分支锁 |
| 交付文档 | `docs/plans/agent/P3-2B-A.md` | 本文件 |

---

## 二、锚来源（legacy 捕获，禁止重捕获）

- 锚已在 P3-2A 锚先行阶段由 legacy 捕获，本次**只读比对、未重捕获**：
  - `tests/fixtures/golden_origF02_fingerprint.txt`（12 scenes：151/166/167/206/226/233/230/244/354s0/354s1/42in1ResetSwitch/12in1）
  - `tests/fixtures/golden_origF06_fingerprint.txt`（9 scenes：175/193/221/232/234/N625092/AC08/64in1NoRepeat/KS7010）
  - `tests/fixtures/golden_origF07_fingerprint.txt`（1 scene：KS7013B，20 steps）
- 既有 `mapper_p3a_anchor_test` 原样保留且必须通过（含三族在内的锚，总检查数 **606**，Passed 606 / Failed 0）。

---

## 三、迁移说明

### origF02（board 151/166/167/206/226/233/230/244/354 + 600 · `boards/f02.rs` · 13 单测）

- `F02`，`owns_board` 认 10 个板码；未知 board → `BadSpec`。
- cells 顺序/tag/长度逐字 legacy：151 `REGS(8)`；166/167 `DREG(4)`；206 `CMD(1), DREG(8)`；226/233 `RST(1), LATC(2)`；230 `RST(1), LATC(1)`；244 `PREG(1), CREG(1)`；354 `ADDR(2), DATA(1)`；600 `REGS(2), CTRL(1)`；`STATE_LEN = 16`。
- write/reset/power/sync 逐分支照搬 legacy：151 `(A>>12)&7`；166/167 `(A>>13)&3` + `base/bank` 分支（167 在 `0x08` 分支交换 8000/C000 对）；206 `A&0x8001` 命令/数据掩码；226/233 `latche[A&1]` 与 233 toggle 拼 bit5；230 reset 分支 vs bank 分支；244 V bit3 选 `CHR_PERM`/`PRG_PERM`（表逐字）；354 `(A&0xFFFF)` latch + `prg` 公式 + `SetChrMappingWritable`（`spec.chr_kb` 采样自 `g_bus.chr_size()[0]/1024`）+ 写窗口 `submapper==1 ? $E000-$FFFF : $F000-$FFFF`；600 `A&0xE000` 三分支（`$8000` no-op 无 Sync）。
- 仅 233/230/354 安装 `info->Reset`（legacy 同）；三者 Reset 分别 toggle RST / toggle RST / 清两 cell；`StateRestore` 只重跑 Sync。

### origF06（board 175/193/221/232/234 + 601/602/603 · `boards/f06.rs` · 11 单测）

- `F06`，`owns_board` 认 8 个板码（175/193/221/232/234/601/602/603）；未知 board → `BadSpec`。
- cells：175 `REG(1), MIRR(1)`；193 `CHR(8), PRG(8), MIR(1)`；221 `CMD(2), BANK(2)`；232 `BANK(1), PREG(1)`；234 `BANK(1), PREG(8)`；601 `MIRR(1), REG(1)`；602 `REG(4)`；603 `PREG(3)`。
- 运行时字段（不入存档）：175 `delay`；221 `ass`（u16 计数）。
- 175：写 `$8000`/`$A000` 置 `delay=1` 并 Sync（`delay != 0` 时跳过 PRG16 8000/PRG8 C000 两条）；read 窗口 `$8000-$FFFF` 在 `A == $FFFC` 清 `delay` 并重 Sync，返回 `CartBR(A)`。
- 193：`(A&3)` 下标写 `CHR/PRG/MIR`；mirror cell 初值 0 → `setmirror(0^1)=1`。
- 221（UNIF N625092 同板）：`A<$C000` 记完整 16 位地址到 `CMD`；`A==$80F8` 用 `ass` 同写 8000/C000 两半（无通用 Sync）；否则 Sync；`A>=$C000` 记 `A&7` 到 `BANK`；Reset 清两 cell 并 `ass += 1`（不 Sync）。
- 232：`A<$C000` → `BANK` else `PREG`；Sync 按分支映射。
- 234：读窗口 `$FF80-$FF9F`（BANK 为零时锁存 bus_value）与 `$FFE8-$FFF7`（PREG）；写不做任何事；Reset 清两 cell 并 Sync。
- 601 AC08：写 `$4025` 置 `MIRR=((V>>3)&1)^1`、`$8001` 置 `REG=(V>>1)&0x0F`、其余 `REG=V&0x0F`。
- 602 BMC64in1nr：写 `$5000-$5003` 分支；Reset 为空。
- 603 KS7010：写 `$4020-$FFFF` 仅 `$4025` 反应；Reset 递增 `PREG[0]/[1]/[2]` BCD 式计数（`0x10` 进位）并 Sync。
- 仅 193/221/234/603 安装 `info->Reset`（legacy 同；193 Reset 为空 plan）。

### origF07（UNIF KS7013B board 604 · `boards/f07.rs` · 5 单测）

- `F07`，`owns_board` 只认 604；未知 board → `BadSpec`。
- cells：`REGS(1), MIRR(1)`；`STATE_LEN = 16`。
- power：清 `REG`/`MIRR` → Sync（PRG16 8000=REG、PRG16 C000=~0、Mirror=MIRR、CHR8 0）→ `InstallWrite(184, $6000-$7FFF)`、`InstallRead(CART_BR, $8000-$FFFF)`、`InstallWrite(185, $8000-$FFFF)`。
- write：`A < $8000` → `REG=V`；否则 `MIRR=(V&1)^1`；随后 Sync。
- reset：仅清 `REG`（`MIRR` 存活）并 Sync；`info->Reset` 无条件安装（legacy `UNLKS7013B_Init` 同）。
- resync（`GameStateRestore`）= Sync；snapshot 16 字节 StrategyA body（`mapper_number` @ `dst[0..4]`）。

### C++ 桥（唯一 C-ABI 调用点；GPL 头 + CRLF）

- `src/mapper_p3a_rust.{h,cpp}`（三族共用；F02 在 commit 1 新增，F06/F07 追加）：
  - F02：`F02RustInit/Power/Reset/StateRestore`；`kF02Reads` 空、`kF02Writes` 8 thunk（147–154）；354 写 thunk 采样 `g_bus.chr_size()[0]/1024` 到 `spec.chr_kb`；`info->Reset` 仅 233/230/354。
  - F06：`F06RustInit/Power/Reset/StateRestore`；`kF06Reads` 3 thunk（169/177/178）其中 175 `forward_f06_read(A,0,id)` 后 `return CartBR(A)`、234 先 `r=CartBR(A)` 再 `forward_f06_read(A,r,id)` 后 `return r`；`kF06Writes` 12 thunk（170–176,179–183）；`info->Reset` 仅 193/221/234/603。
  - F07：`F07RustInit/Power/Reset/StateRestore`；`kF07Reads` 空（`nullptr,0`）、`kF07Writes` 2 thunk（184/185）；`info->Reset = F07RustReset` 无条件。
  - 三族均 `register_cells(init)`；未知 event → `BadSpec`。
- legacy 源文件裁剪为 trampoline（保留 GPL 头与既有 include / `kMapper*Register`）：
  - F02：`151.cpp`、`subor.cpp`(166/167)、`206.cpp`、`bmc42in1r.cpp`(226/233)、`230.cpp`、`244.cpp`、`354.cpp`、`12in1.cpp`(600)。
  - F06：`175.cpp`、`193.cpp`（保留 `kMapper193Register`）、`n625092.cpp`(221)、`232.cpp`、`234.cpp`、`ac-08.cpp`(601)、`bmc64in1nr.cpp`(602)、`ks7010.cpp`(603)。
  - F07：`ks7013.cpp`(604)。

---

## 四、变异体（10/10 实跑闭合：注入→红→还原→绿，无残留；另 1 条存活如实登记）

Rust 腿（`cargo test -p fceux11-mapper --lib`，基线 375/0；UNIF 腿为 `-p fceux11-formats --lib` 171/0）；桥腿为重建 `fceux11_mapper_p3a_anchor_test` 后跑 `mapper_p3a_anchor_test`（golden 只读比对，总检查 606）：

| # | 注入点 | 预期红点 | 实跑读数 |
|---|---|---|---|
| M1 | `f02.rs` 244 `CHR_PERM[((val >> 4) & 7)]` → `& 3` | 244 映射分支 | **未红**：375 passed / 0 failed（244 单测只写 row 2 col 3 与 row 3 col 2，未覆盖 rows 4–7）→ 如实登记为测试覆盖缺口，未计入闭合数 |
| M1b | `f02.rs` 354 `prg = (ld & 0x3F) \| ...` → `ld & 0x1F` | 354 映射公式 | 红：374 passed / 1 failed（`boards::f02::tests::board_354_latch_branches_chr_mapping_and_reset`），exit 101 → 还原 375/0 |
| M2 | `f02.rs` reset `let r = self.u8_at(0, 0) ^ 1;` → 去掉 `^ 1` | reset toggle | 红：373 passed / 2 failed（`board_226_and_233_bank_and_reset_toggle`、`board_230_reset_branch_and_toggle`）→ 还原 375/0 |
| M3 | `unif.rs` `KS7013B` `board_code: 604` → `605` | UNIF 板码 | 红（formats）：170 passed / 1 failed（`unif::tests::test_board_codes_have_their_expected_values`）→ 还原 171/0 |
| M4 | `f06.rs` 175 sync `if self.delay == 0 {` → `!= 0 {` | 175 delay 分支 | 红：374 passed / 1 failed（`boards::f06::tests::board_175_delay_and_read_resync`）→ 还原 375/0 |
| M5 | `f06.rs` KS7010 Reset `if p0 == 0x10 {` → `0x11 {` | 603 BCD 进位 | 红：374 passed / 1 failed（`boards::f06::tests::board_ks7010_reset_carry_and_write_filter`）→ 还原 375/0 |
| M6 | **C++ 桥** `mapper_p3a_rust.cpp` `kF06Reads` 175 项 id `HANDLER_F06_M175_READ` → `HANDLER_CART_BR` | 桥 handler 注册 | 红：重编后 anchor **Passed 584 / Failed 22**（175 场景多步 snapshot mismatch 含 `175_rd_fffc_*`），CTEST_EXIT=8 → 还原 + 重编 → anchor **Failed 0 / RESULT: PASSED**，CTEST_EXIT=0 |
| M7 | `f07.rs` write `self.set_mirr((val & 1) ^ 1);` → `val & 1` | 写分支极性 | 红：373 passed / 2 failed（`writes_latch_reg_and_mirr`、`reset_clears_reg_only_and_snapshot_is_strategy_a`）→ 还原 375/0 |
| M8 | `f07.rs` cells `b"MIRR\0"` → `b"MIRX\0"` | cells tag | 红：374 passed / 1 failed（`cells_match_the_legacy_state_regs`）→ 还原 375/0 |
| M9 | `f07.rs` snapshot `mapper_number` → `mapper_number + 1` | snapshot | 红：374 passed / 1 failed（`reset_clears_reg_only_and_snapshot_is_strategy_a`）→ 还原 375/0 |
| M10 | **C++ 桥** `mapper_p3a_rust.cpp` `F07RustInit` 注释 `mapper_bridge::register_cells(init);` | 桥 cells 注册 | 红：重编后 anchor **Passed 602 / Failed 4**（`KS7013B_state_power`、`KS7013B_state_writes`、`KS7013B_state_after_reset`、`KS7013B_state_after_restore`），CTEST_EXIT=8 → 还原 + 重编 → anchor **Failed 0 / RESULT: PASSED**，CTEST_EXIT=0 |

说明：
- 闭合计数 **10/10**：F02 3 条（M1b/M2/M3）、F06 3 条（M4/M5/M6）、F07 4 条（M7/M8/M9/M10）；覆盖类别：写/映射分支（M1b/M4/M7）、reset（M2/M5）、cells（M8）、桥 handler（M6）、桥 cells（M10）、snapshot（M9）、UNIF 板码（M3）。
- **M1 存活登记**：`f02.rs` 244 的 CHR 行掩码 `& 7` 改成 `& 3` 未被现有单测/golden 捕获（244 单测只写 `(2<<4)|3|8` 与 `(3<<4)|2` 两组值；`for row in CHR_PERM` 只验 `v < 8` 不验索引行为）。代码本身与 legacy 逐字一致，但该测试覆盖缺口建议后续补测（本轮未改已冻结的提交，仅登记）。

---

## 五、门禁读数

| 门禁 | 读数 |
|---|---|
| 全量构建（`ninja -j 4` @ `build/wt-p3a-build`） | **EXIT=0**（最终 `ninja: no work to do` 复核） |
| `ctest -LE perf` | **93/93 passed, 0 failed, 345.85s, CTEST_LE_EXIT=0**（基线 92 + 新增 `mapper_p3a_migration_test` = 93；其中 `mapper_load_test` 3.24s、`mapper_p3a_anchor_test` 5.77s、`mapper_p3a_migration_test` 3.21s、`mapper_unif_table_test` 3.67s，全绿） |
| `cargo test -p fceux11-mapper --lib` | **375 passed / 0 failed**（基线 340；F02/F06/F07 共 +35） |
| `cargo test -p fceux11-formats --lib` | **171 passed / 0 failed** |
| `cargo test -p f11qa` | 全绿：lib **185/0** + 集成 5/0、6/0、4/0（退出 0） |
| `scripts/license_headers/check.py` | scanned **700** / allowed **58**，OK，**EXIT=0** |
| `mapper_p3a_migration_test` 直接计数 | **Passed 346 / Failed 0 / RESULT: PASSED** |
| `mapper_unif_table_test` | `total 158, rust-covered 74, legacy 84`，RESULT: PASSED |
| `mapper_p3a_anchor_test` | Passed 606 / Failed 0 / RESULT: PASSED（golden 未重捕获） |
| `mapper_load_test`（A1） | ctest Passed |
| `gen_unif_board_codes.py --check` | `checked 158 names, rust-covered 74, mismatches 0`，EXIT=0 |
| `mapper_legacy_audit.py --self-test` | **8/9**（仅 M6 对 PLAN_BASELINE 失败；按约定未改 PLAN_BASELINE） |
| 变异体 | **10 / 10** 闭合（另 M1 存活如实登记） |

**`mapper_legacy_audit.py --self-test` M6 偏差（参考，PLAN_BASELINE 未改；基线含 pilot 的 F40/F41，偏差来自本次三族）**：

| 字段 | 计划（PLAN_BASELINE） | 实测 | 偏差 |
|---|---|---|---|
| `ines_total` | 235 | 235 | 0 |
| `ines_rust` | 121 | 135 | +14 |
| `ines_legacy` | 114 | 100 | −14 |
| `unif_total` | 158 | 158 | 0 |
| `unif_rust` | 67 | 74 | +7 |
| `unif_legacy` | 91 | 84 | −7 |
| `init_total` | 341 | 341 | 0 |
| `init_rust` | 155 | 174 | +19 |
| `init_legacy` | 186 | 167 | −19 |
| `registered_legacy_init` | 173 | 154 | −19 |
| `unregistered_legacy_init` | 13 | 13 | 0 |
| `legacy_files_registered` | 118 | 101 | −17 |
| `legacy_lines_registered` | 20318 | 18915 | −1403 |

集成者合并后按偏差表 rebase PLAN_BASELINE。

---

## 六、共享文件改动逐项 + 合并注意

| 文件 | 最小改动 | 合并注意 |
|---|---|---|
| `src/rust/crates/fceux11-mapper/src/boards/mod.rs` | +3 行 `pub mod f02; f06; f07;`（commit 1/2/3 各 1） | 追加 |
| `src/rust/crates/fceux11-mapper/src/dispatch.rs` | +import F02/F06/F07、`f0X_owns/create_f0X`、`impl MapperBoard for F02/F06/F07`、`FAMILIES` 末尾三行（索引 13/14/15）；测试名单与 owns/create 断言 | 表序 `...,f41,f02,f06,f07`；其他族合并时保持追加末尾并同步名字/索引测试 |
| `src/rust/crates/fceux11-mapper/src/plan.rs` | +`HANDLER_F02_*`（147–154）、`HANDLER_F06_*`（169–183）、`HANDLER_F07_KS7013B_{LO,HI}_WRITE`（184–185）；header-sync 列表 +25 行；冻结测试 `the_f0X_handler_ids_are_frozen_and_disjoint` 3 个 | id 独占 147–154 / 169–185，不可复用 |
| `src/rust/build.rs` | +`#define FCEUX11_MAPPER_HANDLER_F0*` 共 25 行 | 与 plan.rs 常量锁绑定 |
| `src/mapper_rust_exec.cpp` | +25 条 `static_assert`（F02 8 / F06 15 / F07 2） | 无新 op switch |
| `src/rust/crates/fceux11-mapper/src/lib.rs` | C-ABI 调用名单 + 共享模板名单 + `src/mapper_p3a_rust.cpp`（commit 1）；守卫测试 `the_p3a_f02_boards_are_rust_backed` / `..._f06_...` / `..._f07_...` | 名单为精确集合，合并按字母序并入 |
| `src/CMakeLists.txt` | commit 1：`fceux11_core` 源列表 + `mapper_p3a_rust.cpp` | 追加（触发 CMake reconfigure ⇒ 全量重编） |
| `tests/CMakeLists.txt` | commit 1：注册 `fceux11_mapper_p3a_migration_test` 与 `add_test(NAME mapper_p3a_migration_test ...)` | 追加；ctest 总数 92 → 93（-LE perf） |
| `scripts/mapper_audit/mapper_legacy_audit.py` | commit 1：`RUST_IMPL_FILES` + `src/mapper_p3a_rust.cpp`（**未改 PLAN_BASELINE**） | 集成者合并后统一 rebase PLAN_BASELINE（见 §五偏差表） |
| `src/rust/crates/fceux11-formats/src/unif.rs` | 7 条表项映射（600/226/221/601/602/603/604）、`UNIF_RUST_BOARD_COUNT` 67→74、测试计数 74/84、spot checks、上限 `<= 629`、头注释 | 与 `mapper_unif_table_test.cpp` 数字联动；其他 worker 新增 UNIF 表项时须同步本计数 |
| `tests/f11qa/boards/mapper_unif_table_test.cpp` | matched 45 / unregistered 29、covered 74、legacy 84 | 同上（commit 1/2/3 各更新一次） |
| `src/mapper_p3a_rust.{h,cpp}` | 新桥文件（F02 commit 1 建，F06/F07 追加） | 新增/三族共享；集成者注意 `RUST_IMPL_FILES` 已含该文件 |
| `src/boards/{151,subor,206,bmc42in1r,230,244,354,12in1,175,193,n625092,232,234,ac-08,bmc64in1nr,ks7010,ks7013}.cpp` | 裁剪 legacy 实现为 `F0XRustInit` trampoline（见 §三） | 族内独占；193 保留注册，其余注册状态同 legacy |
| `src/rust/crates/fceux11-mapper/src/boards/f02.rs`、`f06.rs`、`f07.rs` | 新族模块（纯状态机 + 单测） | 新增文件 |
| `tests/f11qa/boards/mapper_p3a_migration_test.cpp` | 新门禁测试（直接 Rust ABI 断言 346 条） | 新增文件（commit 1 建，F06/F07 追加） |
| `tests/fixtures/golden_origF0{2,6,7}_fingerprint.txt` | **只读未改（禁止重捕获）** | — |
| `src/rust/.../ffi.rs`、`state_cells.rs`、`events.rs`、`mapper_rust_bridge.*`、`mapper_cases/`、`tests.json`、A1 名单、`ines_bmap.h`、`unif_bmap.h` | **未改** | — |

---

## 七、Caveat / 未验证项

1. **UNIF 221 共享**：`N625092` 映射到 board code 221（registry 无 `MapperEntry` ⇒ `unregistered_legacy_init` 保持 13），与 iNES 221 共用 `F06` 板体；`mapper_unif_table_test` 与 `mapper_load_test` 均绿。
2. **legacy 怪癖逐字保留**：221 的 `$80F8` 无通用 Sync、234 写空操作、603 Reset BCD-like 进位（`0x10`）、175 的 delay 分支与 `$FFFC` 读清 delay、233/230 Reset toggle RST、354 `submapper` 窗口差、600 `$8000` no-op、604 Reset 清 REG 保 MIRR 且无条件装 `info->Reset`。
3. **M1 存活（测试覆盖缺口）**：244 的 `CHR_PERM` 行掩码 `& 7` 未被现有单测/golden 锁住（详见 §四说明）；建议后续补一条 rows 4–7 的断言（本轮未改冻结提交）。
4. **PLAN_BASELINE 未 rebase**（按要求不改）：`--self-test` 8/9（M6 偏差见 §五），集成者合并后需更新。
5. **构建环境**：`vcvars64.bat` 在本机挂起，构建用 `build/wt-p3a-build/msvc_env.ps1` / `ninja_env.ps1` 手动 MSVC 环境；每次 Rust 源改动会重写生成头 `src/rust/fceux11_rust.h`（未跟踪）⇒ C++ 全量重编（约 750–800 步 + LTCG 链接，机器并发链接时很慢）。
6. **树内文档换行**：本文件 CRLF；新增 C++ 文件 GPL 头 + CRLF；新增 Rust 文件 LF（worktree `core.autocrlf=true`，index 为 LF）。
7. **未验证项**：未跑 perf 类测试（`-L perf` 过滤）、未跑 CI、未跑 `mapper_legacy_audit.py --expect-baseline` 的完整对齐（仅 `--self-test` 8/9）；未改版本号 / `CHANGELOG.md` / `AGENTS.md` / 主计划 / P3 协议 / 第 2 批基线文档；未重捕获任何 golden；未 push、未建分支、未触碰主树。
