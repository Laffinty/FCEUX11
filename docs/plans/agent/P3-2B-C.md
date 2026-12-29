# P3-2B-C 交付文档（origF19 / origF20 / origF21 / origF43 / origF44 / origF45 / origF46 / origF49）

> 角色：Worker（P3 第 2 批 · 迁移 worker C）
> 工作树：`build/wt-p3c`（detached worktree，基于 `81a4f9f`，无分支）
> 提交：8 族迁移 + 1 个前置 op 27 移植 + 本交付文档（详见 §一）
> 稳定键：`origF19` · `origF20` · `origF21` · `origF43` · `origF44` · `origF45` · `origF46` · `origF49`
> 依据：P3 协议 r4（§四 交付物格式）+ 第 2 批迁移基线 + parent 指示（移植集成者 op 27 `fa6e37d`）

---

## 一、提交清单

| 序 | 提交 | 内容 | 文件数 | 增/删 | 目标门禁读数（提交时） |
|---|---|---|---|---|---|
| 1 | `b9bf082` | origF19（mapper 181/185 + UNIF 13in1JY110） | 17 | +2228 / −162 | 定向构建 EXIT=0 · 定向 ctest 4/4 · cargo mapper 356/0 · formats 171/0 · license OK · gen_unif 68/0 |
| 2 | `ddb2524` | origF20（mapper 77 + UNIF Ghostbusters63in1） | 14 | +1220 / −134 | 定向构建 EXIT=0 · ctest 4/4 · mapper 369/0 · formats 171/0 · license OK · gen_unif 69/0 |
| 3 | `6049181` | origF21（mapper 103 + UNIF KS7030）+ F20/F21 `FCEU_MemoryRand` 初值重放补丁 | 14 | +1442 / −218 | 定向构建 EXIT=0 · ctest 4/4 · mapper 380/0 · formats 171/0 · license OK · gen_unif 70/0 |
| 4 | `4f61418` | origF43（UNIF RT-01） | 13 | +500 / −35 | 定向构建 EXIT=0 · ctest 4/4 · mapper 387/0 · formats 171/0 · license OK · gen_unif 71/0 |
| 5 | `240b4c4` | origF44（UNIF DREAMTECH01） | 13 | +608 / −36 | 定向构建 EXIT=0 · ctest 4/4 · mapper 395/0 · formats 171/0 · license OK · gen_unif 72/0 |
| 6 | `81e15f5` | **op 27 `SetPrg2r` 移植**（来自集成者 `fa6e37d`） | 7 | +191 / −7 | 定向构建 EXIT=0 · ctest 7/7（含 `mapper_op_prg2r_test`）· mapper 396/0 · formats 171/0 · license OK · gen_unif 72/0 |
| 7 | `e67d831` | origF45（UNIF NovelDiamond9999999in1） | 13 | +604 / −35 | 定向构建 EXIT=0 · ctest 7/7 · mapper 404/0 · formats 171/0 · license OK · gen_unif 73/0 |
| 8 | `065e610` | origF46（UNIF MARIO1-MALEE2） | 10 | +569 / −26 | 定向构建 EXIT=0 · ctest 7/7 · mapper 412/0 · formats 171/0 · license OK · gen_unif 74/0 |
| 9 | `2587528` | origF49（UNIF SB-2000） | 13 | +954 / −131 | 定向构建 EXIT=0 · ctest 7/7 · mapper 424/0 · formats 171/0 · license OK · gen_unif 75/0 |
| 10 | 本提交 | 交付文档 `docs/plans/agent/P3-2B-C.md` | 1 | 新增 | — |

合计 `git diff --stat 81a4f9f..2587528`：**36 files changed, 8254 insertions(+), 722 deletions(-)**。

---

## 二、需求清单 / 资源分配（实际使用）

| 需要 | 值 | 用途 |
|---|---|---|
| 新 handler id | **210** F19 WRITE · **211/212/213** F20（M77_WRITE / GHOST_WRITE / GHOST_READ）· **214–224** F21（103 与 KS7030 共 11 个）· **227** F43 READ · **228** F44 WRITE · **229** F45 WRITE · **230/231** F49 READ/WRITE（`230..231 origF49` 配对；`plan.rs` 注释与测试明确 READ=230、WRITE=231）· **F46 无自定义 handler**（只用 CART_BR / CART_BW=0；基线未给区间） | 全部落在预分配 210..224 / 227..231 内，互斥检查测试 `the_p3_worker_c_handler_ids_are_frozen_and_disjoint` 全量覆盖 |
| 新 op kind | **27 `SetPrg2r`**（从集成者 `fa6e37d` 移植，见 §三 op 27 节）；其余复用 1..26 | F46 精确等价 legacy `setprg2r(0x10,$7000,0)` / `setprg2r(1,$6000,0)`，不再用 `SetPrg4r` 变通 |
| 板码 board code | UNIF-only sentinel：609（13in1JY110，已在 commit1 前分配）/ 610 Ghostbusters63in1 / 611 KS7030 / 612 RT-01 / 613 DREAMTECH01 / 614 NovelDiamond9999999in1 / 615 MARIO1-MALEE2 / 616 SB-2000；iNES 数：181/185、77、103 | 写入 `fceux11-formats/src/unif.rs`（sentinel 600..629 内）；F44..F49 在各自 commit 单独抬升 `UNIF_RUST_BOARD_COUNT` |
| UNIF 表 | `unif.rs` 8 族覆盖；C++ 表测试冻结值同步 68→69→70→71→72→73→74→75 | 最终 `checked 158 names, rust-covered 75, mismatches 0` |
| 新测试 | `tests/f11qa/boards/mapper_p3c_migration_test.cpp`（commit1；8 族 legacy golden 只读 + 直接 ABI 断言 `abi_check_f19/f20/f21/f43/f44/f45/f46/f49`）；`mapper_op_prg2r_test.cpp`（`fa6e37d` 带来）；`mapper_unif_table_test.cpp` 计数同步 | ctest 总数 93→**94**（`mapper_op_prg2r_test`）；迁移测试最终 **Passed 767 / Failed 0** |
| Rust 单测 | `boards/f19.rs` / `f20.rs` / `f21.rs` / `f43.rs` / `f44.rs` / `f45.rs` / `f46.rs` / `f49.rs` 各自内嵌单测；`lib.rs` 每族一条 trampoline/桥守卫测试 | cargo mapper 356→369→380→387→395→396→404→412→**424/0** |
| 交付文档 | `docs/plans/agent/P3-2B-C.md` | 本文件 |

---

## 三、锚来源（legacy 捕获，只读未重捕获）

- 8 份冻结指纹 `tests/fixtures/golden_origF{19,20,21,43,44,45,46,49}_fingerprint.txt` **只读未改**（全部未重捕获）：
  - `mapper_p3c_anchor_test`（legacy 驱动）：origF19/F20/F21 原样通过；
  - `mapper_p3d_anchor_test`（legacy 驱动）：origF43/F44/F45/F46/F49 原样通过（含步骤数 5 / 15 / 17 / 12 / 35）；
  - `mapper_p3c_migration_test`：每键双驱动子进程（`--p3c-child` / `--p3d-child`）+ golden 只读比对 + 直接 Rust C ABI 断言，最终 **Passed 767 / Failed 0 / RESULT: PASSED（exit 0）**。
- 未新增/修改 `mapper_cases/`、`tests.json`、A1 名单、`ines_bmap.h`、`unif_bmap.h`。

---

## 四、迁移说明

### origF19（`boards/f19.rs`，iNES 181/185 + UNIF 13in1JY110 board 609）
- 单写 handler 210；181/185 共用 PRG/handler 计划，差异在 Sync（185 dummy CHR 填 0xFF，以 `SetChr8r(0x10,0)` 等价；181 bit0 切换）。
- cells：iNES 侧 `DREG`；UNIF 侧 `BNM/BMV/PRGB`（legacy 注册顺序）。
- power：`SetChr8r(0x10,0)`/`SetChr8(0)` 分支 + `SetPrg16(0x8000,0)` + `SetPrg16(0xC000,~0)` + handler；UNIF 13in1JY110 走原 `sync_13in1` 全部分支（含 case 1→4 fallthrough）。
- resync 重放 Sync；无 Reset；snapshot 16 字节 StrategyA。

### origF20（`boards/f20.rs`，iNES 77 + UNIF Ghostbusters63in1 board 610）
- handlers 211（77 写）/ 212（610 写）/ 213（610 读：bank==1 返回 CPU 数据总线）。
- cells：77 `LATC(1)`；610 `REG0/BANK/CROM` 等；桥 Init 对 legacy `FCEU_gmalloc*` / `FCEU_MemoryRand` 的 cell 调用 `FCEU_MemoryRand(ptr,len,true)` 重放（F47 先例，默认 RAMInitOption 0 全 0 一致）。
- 77 Sync：`SetPrg32(0x8000,latche&7)` + `SetChr2(0,0x0000,latche>>4)` + `SetChr2r(CRAM,0x0800,2)` + `SetChr4r(CRAM,0x1000,0)`；610 Sync 按 reg0 分支（`SetPrg16r` ×2 / `SetPrg32r`）并 `SetMirror((reg0&0x40)>>6)`；begin 发 op 22/23。
- reset/resync 均按 legacy（Reset 清 latche/regs 后 Sync）；snapshot 16 字节。

### origF21（`boards/f21.rs`，iNES 103 + UNIF KS7030 board 611）
- handlers 214–224（103：M103_RAM_WRITE0/1、WRITE0/1/2；KS7030：RAM_WRITE0/1、WRITE0/1、RAM_READ0/1）。
- cells：`WRAM`（103 16 KiB / KS7030 32 KiB 按 legacy `FCEU_gmalloc_unique`，桥 `FCEU_MemoryRand` 重放）+ 寄存器 cells；`Close` 为 no-op（F19 先例；Rust 上下文下次 Init 释放）。
- Sync：103（`SetChr8(0)`、`SetPrg8` 0xC/0xF、分支 reg0 的 0x6000 映射、`SetPrg8(0xA000,0xD)`、固定 `SetPrg4r` 27/29、WRAM `SetPrg4r` 2/3、`SetMirror(reg1^1)`）；KS7030（`SetChr8(0)`、`SetPrg32(0x8000,~0)`、`SetPrg4r` reg0 / 8+reg1 等）。
- power：103 7 窗口 / KS7030 7 窗口；无 Reset；`GameStateRestore` 走 resync；snapshot 16 字节。

### origF43（`boards/f43.rs`，UNIF RT-01 board 612）
- 无 cells；begin/write/reset/resync 均空 plan；power 7 ops：`SetPrg16(0x8000,0)`、`SetPrg16(0xC000,0)`、`SetChr2` ×4（0/0x800/0x1000/0x1800）、`InstallRead(227,0x8000-0xFFFF)`。
- 桥 read thunk 227：`$CE80-$CEFF` / `$FE80-$FEFF` 返回 `0xF2 | (xoroshiro128plus_next() & 0x0D)`，其余 `CartBR(A)`（`xoroshiro128plus_next` 以 `extern u64` 声明，同 legacy rt-01 语义）。
- 仅设 `info->Power`；snapshot 16 字节。

### origF44（`boards/f44.rs`，UNIF DREAMTECH01 board 613）
- 单 cell `LATC(1)`；power 5 ops（`SetPrg16(0x8000,latche)`、`SetPrg16(0xC000,8)`、`SetChr8(0)`、`InstallRead(CART_BR,0x8000,0xFFFF)`、`InstallWrite(228,0x5020,0x5020)`）。
- write 228（仅 `$5020`）：`latche = V & 7`，发 `SetPrg16` 两条 Sync op；resync 重放 Sync；无 Reset；`info->Power` + `GameStateRestore`。snapshot 16 字节。

### origF45（`boards/f45.rs`，UNIF NovelDiamond9999999in1 board 614）
- 单 cell `L1(1)`；begin 空；power 4 ops：`InstallWrite(229,0x8000,0xFFFF)`、`InstallRead(CART_BR,0x8000,0xFFFF)`、`SetPrg32(0x8000,0)`、`SetChr8(0)`。
- write 229：`latch = A & 0xFF`（忽略 V），`DoNovel()` = `SetPrg32(0x8000,latch&3)` + `SetChr8(0,0,latch&7)`；resync 重放 `DoNovel()`（golden `restore=1`）；无 Reset（golden `reset=0`）。`info->Power` + `GameStateRestore`。snapshot 16 字节。

### origF46（`boards/f46.rs`，UNIF MARIO1-MALEE2 board 615）
- 无自定义 handler（只用 CART_BR/CART_BW=0）；单 cell `WRAM(2048)`，桥 Init 调 `FCEU_MemoryRand` 重放；begin 发 op 22 `SetupCartPRGMapping(0x10, WRAM cell, 2048, ram)`。
- power 8 ops，**严格 legacy 语句顺序**：`SetPrg2r(0x10,0x7000,0)` → `InstallRead(CART_BR,0x8000,0xFFFF)` → `InstallRead(CART_BR,0x6000,0x67FF)` → `InstallRead(CART_BR,0x7000,0x77FF)` → `InstallWrite(CART_BW,0x7000,0x77FF)` → `SetPrg2r(1,0x6000,0)` → `SetPrg32(0x8000,0)` → `SetChr8(0,0,0)`。
- 无 Reset/Close/GameStateRestore（golden `power=1;reset=0;close=0;restore=0`）；write/reset/resync 空 plan；snapshot 16 字节。

### origF49（`boards/f49.rs`，UNIF SB-2000 board 616）
- 5 个 cell（legacy 注册顺序）：`WRAM(524288)`、`PREG(8)`、`IRQA(1)`、`IRQC(2)`、`IRQL(2)`；桥 Init 调 `FCEU_MemoryRand(g_f49_wram,524288,true)` 重放；`info->battery` 时 `addSaveGameBuf(WRAM cell, 524288)`；begin 发 op 22 `SetupCartPRGMapping(0x10, WRAM cell, 524288, ram)`。
- power 13 ops：Reset 状态（`preg[i]=i`、`IRQa=0`，不清别的）+ Sync 7 ops（`SetChr8(0)`、`SetPrg8r(0x10,0x6000,0)`、i=0..3 按 `preg[i]&0x80` 选 chip 0x10/0 的 `SetPrg4r(0x8000+i*0x1000, preg[i]&0x7F)`、`SetPrg16(0xC000,1)`）+ 6 窗口 install（`CartBR` 6000-7FFF、`CartBW` 6000-7FFF、`CartBR` 8000-FFFF、`CartBW` 8000-BFFF、`InstallWrite(231,4020-5FFF)`、`InstallRead(230,4020-5FFF)`）。
- write 231：`$4027` PCM 由 C++ thunk 直接 `fceu11::g_bus.write(0x4015,0x10)` + `write(0x4011,V>>1)` 后返回（不进 Rust）；其余进 Rust：`$4032` → `IRQa &= ~V`（空 plan）、`$4040-$4047` → `preg[A&7]=V` + Sync、其余空 plan。
- read 230：C++ thunk 按 legacy 实现（`$4033` → `X6502_IRQEnd(FCEU_IQFCOUNT)` 返回 0xFF；其余 `FCEU_printf("unk read: %04x\n",A)` 返回 0xFF）；Rust `read_into` 恒空 plan（ABI read 入口经迁移测试验证无副作用）。
- `info->Reset`（`reset_into` 只重置 preg/IRQa、不 Sync、不发 op）、`info->Power`、`info->Close`（no-op，F19 先例）、`GameStateRestore`（resync = Sync）。snapshot 16 字节。

### op 27 `SetPrg2r` 移植记录（提交 `81e15f5`）
- 来源：集成者提交 `fa6e37d`（基于 `81a4f9f`）——`aux=chip, a=CPU address, b=2KiB bank`，`PlanOp::set_prg2r(chip,addr,bank)`，执行器 `setprg2r(aux, op.a, op.b)`，并带 `tests/f11qa/boards/mapper_op_prg2r_test.cpp` 与新宏 `FCEUX11_MAPPER_OP_SETPRG2R`。
- 移植方式：detached worktree 内 `git cherry-pick --no-commit fa6e37d`（**无冲突**），未建分支、未改主树；手动 release cargo 更新生成头（含 `#define FCEUX11_MAPPER_OP_SETPRG2R 27`）后单独提交。
- 改动 7 文件（+191/−7）：`plan.rs`（`OpKind::SetPrg2r=27` + `set_prg2r` + 冻结/header-sync 测试）、`build.rs`（define 27）、`mapper_rust_exec.cpp`（static_assert 27 + switch case）、`tests/CMakeLists.txt`（注册 `mapper_op_prg2r_test`）、`mapper_op_prg2r_test.cpp`（新）、`mapper_op_chr2r_test.cpp` / `mapper_op_prg16r32r_test.cpp`（未知 kind 断言 27→28）。
- 门禁（移植提交时）：定向构建 EXIT=0、定向 ctest **7/7**（含 `mapper_op_prg2r_test` 1.29s）、cargo mapper **396/0**、formats 171/0、license OK、gen_unif 72/0。op 27 自身变异闭合归 `fa6e37d`；本批 16 条变异全部针对 8 族。
- 后续 F46 直接以 op 27 发 `SetPrg2r`，不再用 `SetPrg4r` 变通。

### C++ 桥（唯一 C-ABI 调用点）
- `src/mapper_p3c_rust.{h,cpp}`（commit1 新增；8 族各持独立 BridgeState / handler 表 / 复用 Plan 缓冲，按 commit 逐族追加）。
- 各 legacy 板文件裁剪为 trampoline（保留 GPL 头与 `#include "mapinc_bus.h"`，仅 `fceu11::FxxRustInit(info, <board>)`）：`185.cpp`、`bmc13in1jy110.cpp`、`77.cpp`、`ghostbusters63in1.cpp`、`103.cpp`、`ks7030.cpp`、`rt-01.cpp`、`dream.cpp`、`novel.cpp`、`malee.cpp`、`sb-2000.cpp`。
- 守卫测试（`lib.rs` 每族一条）：trampoline 断言 `FxxRustInit(info, <code>)` + legacy 词 forbidden 扫描 + 桥 needle 扫描。

---

## 五、变异体（16/16 实跑闭合：注入→红→还原→绿，无残留）

Rust 腿（`cargo test -p fceux11-mapper --lib <module>`；最终全量 424/0；全部变异结束时 `git diff --stat` 为空）：

| # | 族 | 注入点 | 预期红点 | 实跑读数（红） | 还原复跑（绿） |
|---|---|---|---|---|---|
| M19a | F19 | `f19.rs` power `SetPrg16(0xC000, !0u32)` → `0` | 181/185 power 计划 | `boards::f19::tests` 13 passed / **1 failed**（`power_181_and_185_share_the_prg_and_handler_plan_but_differ_in_sync`，f19.rs:504），exit 101 | 14/0 |
| M19b | F19 | `f19.rs` Sync185 dummy `SetChr8r(CHIP_DUMMY_CHR,0,0)` → `SetChr8(0,0,0)`（带 `if use_dummy` 上下文） | 185 Sync/dummy 切换 | 10 passed / **4 failed**（`resync_reapplies_sync_and_reset_is_empty`、`write_185_...`、`write_181_...`、`power_181_...`），exit 101 | 14/0 |
| M20a | F20 | `f20.rs` 77 Sync `SetChr2(0,0,latche >> 4)` → `>> 3` | 77 Sync CHR 页 | 11 passed / **1 failed**（`write_77_latches_the_value_and_syncs`，f20.rs:467），exit 101 | 12/0 |
| M20b | F20 | `f20.rs` 610 Sync `SetPrg16r(...,reg0 & 0x1F, 0x8000)` → `reg0 & 0x0F` | 610 register Sync | 11 passed / **1 failed**（`ghost_write_updates_reg_and_bank_then_syncs`，f20.rs:507），exit 101 | 12/0 |
| M21a | F21 | `f21.rs` KS7030 Sync `SetPrg32(0x8000, !0u32)` → `0u32` | KS7030 Sync | 7 passed / **3 failed**（power/resync/write_ks，f21.rs:545/622/569），exit 101 | 10/0 |
| M21b | F21 | `f21.rs` 103 Sync `SetMirror(reg1 ^ 1)` → `SetMirror(reg1)` | 103 mirror 取反 | 7 passed / **3 failed**（power_103/resync/write_103，f21.rs:455/599/488），exit 101 | 10/0 |
| M43a | F43 | `f43.rs` power `SetPrg16(0x8000,0)` → `1` | RT-01 power 7 ops | 5 passed / **1 failed**（`power_emits_the_six_mapping_ops_and_the_read_handler`，f43.rs:194），exit 101 | 6/0 |
| M43b | F43 | `f43.rs` power `SetChr2(0x1000,0)` + `SetChr2(0x1800,0)` → 两条 `0x1800`（成对唯一上下文注入） | RT-01 power ops | 5 passed / **1 failed**（同上，f43.rs:194），exit 101 | 6/0 |
| M44a | F44 | `f44.rs` Sync `SetPrg16(0x8000,latche)` → `latche & 3` | write 5020 掩码 | 5 passed / **2 failed**（`write_5020_masks_to_three_bits_and_syncs`、`resync_replays_sync_and_reset_is_empty`，f44.rs:254/275），exit 101 | 7/0 |
| M44b | F44 | `f44.rs` Sync `SetPrg16(0xC000,8)` → `9` | Sync 常数窗 | 4 passed / **3 failed**（power/write/resync，f44.rs:236/254/275），exit 101 | 7/0 |
| M45a | F45 | `f45.rs` `DoNovel` `SetPrg32(0x8000,latch&3)` → `latch&7` | DoNovel PRG 掩码 | 6 passed / **1 failed**（`write_latches_the_low_address_byte_and_ignores_the_value`，f45.rs:246），exit 101 | 7/0 |
| M45b | F45 | `f45.rs` power `InstallRead(CART_BR,0x8000,0xFFFF)` → `0xFFFE` | power 窗口 | 6 passed / **1 failed**（`power_installs_both_windows_and_zeroes_the_mapping`，f45.rs:227），exit 101 | 7/0 |
| M46a | F46 | `f46.rs` power `SetPrg2r(CHIP_WRAM,0x7000,0)` → `0x6000` | power 语句顺序/地址 | 6 passed / **1 failed**（`power_installs_the_three_windows_in_legacy_order`，f46.rs:262），exit 101 | 7/0 |
| M46b | F46 | `f46.rs` power `InstallWrite(CART_BW,0x7000,0x77FF)` → `0x7FFF` | write 窗口上界 | 6 passed / **1 failed**（同上，f46.rs:262），exit 101 | 7/0 |
| M49a | F49 | `f49.rs` `$4032` `IRQa &= ~V` → `IRQa |= V` | $4032 掩码 | 10 passed / **1 failed**（`write_4032_clears_irqa_bits_with_an_empty_plan`，f49.rs:389），exit 101 | 11/0 |
| M49b | F49 | `f49.rs` Sync `SetPrg16(0xC000,1)` → `0` | Sync 固定页 | 8 passed / **3 failed**（write_4040/resync/power，f49.rs:399/469/359），exit 101 | 11/0 |

**变异纪律与弃用尝试记录**：
- M19b 与 M43b 首次还原因替换后目标文本不唯一被工具拒绝（`Found 3/2 occurrences`）→ 立即用带上下文/成对唯一片段精确还原并 `git diff --stat` 复核为空，随后重跑闭合（上表为最终读数）。
- M20a 首次候选 `latche & 7` → `latche & 3` **未被 f20 单测捕获**（测试向量 0x5A/0xF3 的 &3 与 &7 同值）→ 改用 `latche >> 4` → `>> 3`（上表）闭合；此为测试向量盲区记录，非产品缺陷。
- M20b 首次候选把 `HANDLER_P3_F20_M77_WRITE` 改成 `HANDLER_CART_BW`（f20.rs 未导入）→ 编译错误 E0425，非断言红；改用 `reg0 & 0x1F` → `0x0F`（上表）闭合。
- 最终全量复核：`cargo test -p fceux11-mapper --lib` **424/0**、`git status` 干净。

---

## 六、门禁读数（最终 HEAD `2587528`）

| 门禁 | 读数 |
|---|---|
| 全量构建（`cmake --build build/wt-p3c-build --parallel 3`） | **EXIT=0**（393 步；干净 HEAD） |
| `ctest -LE perf -j 4`（`gate-p3c.bat`） | **94/94 passed**，0 failed，83.47s，CTEST_EXIT=**0**（93 基线 + `mapper_op_prg2r_test`；含 `mapper_p3c_migration_test` 5.72s、`mapper_p3c_anchor_test` 4.56s、`mapper_unif_table_test` 0.87s、`mapper_op_prg2r_test` 1.82s 全绿） |
| `cargo test -p fceux11-mapper --lib` | **424 passed / 0 failed**（基线 356 → 369 → 380 → 387 → 395 → 396 → 404 → 412 → 424） |
| `cargo test -p fceux11-formats --lib` | **171 passed / 0 failed** |
| `cargo test -p f11qa` | lib **185/0** + 集成 5/0、6/0、4/0（全绿，退出 0） |
| `scripts/license_headers/check.py` | scanned **700** / allowed **58**，OK，**EXIT=0** |
| `gen_unif_board_codes.py --check` | `checked 158 names, rust-covered 75, mismatches 0`，EXIT=0 |
| `mapper_p3c_migration_test` 直接计数 | **Passed 767 / Failed 0 / RESULT: PASSED**，EXIT=0 |
| `mapper_unif_table_test` | matched **45** / unregistered_covered **30**（45+30=75 Rust 覆盖）/ legacy **83** / total 158 |
| `mapper_legacy_audit.py --self-test` | **8 PASS / 1 FAIL**（仅 M6 对 PLAN_BASELINE 失败；按约定未改 PLAN_BASELINE） |
| 变异体 | **16 / 16** 闭合（每族 2 条） |

**`mapper_legacy_audit.py --self-test` M6 偏差（参考，PLAN_BASELINE 未 rebase）**：

| 指标 | 计划 | 实测 |
|---|---|---|
| ines_total | 235 | 235（一致） |
| ines_rust | 121 | **125** |
| ines_legacy | 114 | **110** |
| unif_total | 158 | 158（一致） |
| unif_rust | 67 | **75** |
| unif_legacy | 91 | **83** |
| init_total | 341 | 341（一致） |
| init_rust | 155 | **167** |
| init_legacy | 186 | **174** |
| registered_legacy_init | 173 | **161** |
| unregistered_legacy_init | 13 | 13（一致） |
| legacy_files_registered | 118 | **107** |
| legacy_lines_registered | 20318 | **19305** |

集成者合并后按偏差表 rebase PLAN_BASELINE。

---

## 七、共享文件改动逐项 + 合并注意

| 文件 | 最小改动 | 合并注意 |
|---|---|---|
| `src/rust/crates/fceux11-mapper/src/boards/mod.rs` | +8 行 `pub mod f19/f20/f21/f43/f44/f45/f46/f49;`（逐 commit） | 追加 |
| `dispatch.rs` | `use` + `impl MapperBoard for Fxx`（含 F49 `read`/`reset` 覆写）+ `create_fxx` + `FAMILIES` 末尾行 + names 向量 + owns 索引断言 + create 断言；表序 `...,f44,f45,f46,f49`（索引 17..20；f19..f43 为 13..16） | 追加；兄弟 worker 合并时保持表序与名字/索引测试同步 |
| `plan.rs` | handler 常量 210–224 / 227 / 228 / 229 / 230 / 231（F45=229；F49 READ=230/WRITE=231）；冻结测试 assert/ids 数组/header-sync 列表；**op 27 SetPrg2r**（来自 `fa6e37d`） | id 独占不可复用；op 27 为加性 |
| `src/rust/build.rs` | +handler define（210..224、227..231）+ op 27 define | 与 plan.rs 锁定 |
| `src/mapper_rust_exec.cpp` | +对应 static_assert（210..224、227..229、230/231）+ op 27 switch case | 无其他 switch 改动 |
| `src/rust/crates/fceux11-mapper/src/lib.rs` | 每族一条守卫测试（f19/f20/f21/f43/f44/f45/f46/f49 trampoline+桥 needle） | 追加 |
| `fceux11-formats/src/unif.rs` | 8 个 UNIF 名称 board_code（609..616；F19 的 13in1JY110 在 commit1）+ `UNIF_RUST_BOARD_COUNT` 67→75 + 覆盖率测试同步（legacy 91→83） | 与 C++ `mapper_unif_table_test` 计数必须同 commit 同步 |
| `src/mapper_p3c_rust.{h,cpp}` | 新文件（commit1）；8 族桥逐 commit 追加（含 F46 `FCEU_MemoryRand`、F49 `FCEU_MemoryRand` + `addSaveGameBuf` + `$4027`/`$4033` thunk） | 单一 C-ABI 调用点；与兄弟 worker 文件不重叠 |
| `src/CMakeLists.txt` | +`mapper_p3c_rust.cpp`（commit1） | 追加 |
| `tests/CMakeLists.txt` | +`mapper_p3c_migration_test`（commit1，WORKING_DIRECTORY `${CMAKE_CURRENT_SOURCE_DIR}`）；op 27 移植带 `mapper_op_prg2r_test` 注册 | 追加；ctest 总数 94 |
| `tests/f11qa/boards/mapper_p3c_migration_test.cpp` | 新门禁（commit1；8 族 golden 只读 + `abi_check_f19/f20/f21/f43/f44/f45/f46/f49`） | 新增 |
| `tests/f11qa/boards/mapper_unif_table_test.cpp` | 计数同步：matched 45 不变，unregistered_covered 27→30，covered 72→75，legacy 86→83 | 每族 commit 同步 |
| `tests/f11qa/boards/mapper_op_{prg2r,chr2r,prg16r32r}_test.cpp` | `fa6e37d` 带来（新 op 27 测试 + 未知 kind 27→28） | 来自集成者提交 |
| `scripts/mapper_audit/mapper_legacy_audit.py` | `RUST_IMPL_FILES` + `src/mapper_p3c_rust.cpp`（commit1）；**未改 PLAN_BASELINE** | 集成者统一 rebase |
| `src/boards/{185,bmc13in1jy110,77,ghostbusters63in1,103,ks7030,rt-01,dream,novel,malee,sb-2000}.cpp` | 裁剪 legacy 实现为 `FxxRustInit(info, <code>)` trampoline（保留 GPL 头） | 族内独占 |
| `src/rust/crates/fceux11-mapper/src/boards/f{19,20,21,43,44,45,46,49}.rs` | 新族模块（纯状态机 + 单测） | 新增文件；LF |
| `tests/fixtures/golden_origF*_fingerprint.txt`（8 份） | **只读未改（禁止重捕获）** | — |
| `ffi.rs`、`state_cells.rs`、`events.rs`、`mapper_rust_bridge.*`、`mapper_cases/`、`tests.json`、A1 名单、`ines_bmap.h`、`unif_bmap.h` | **未改** | — |
| 版本号 / `CHANGELOG.md` / `AGENTS.md` / 主计划 / P3 协议 / 迁移基线 | **未改** | — |

---

## 八、Caveat / 未验证项

1. **PLAN_BASELINE 未 rebase**（按约定不得改）：`mapper_legacy_audit.py --self-test` 8/9，仅 M6 失败（偏差表见 §六），集成者合并后统一更新。
2. **F49 handler id 配对**：基线只写 `230..231 origF49` 未指定顺序；本批确定 **READ=230、WRITE=231**，已在 `plan.rs` 常量注释、`build.rs`、`mapper_rust_exec.cpp` static_assert、桥 `kF49Reads`/`kF49Writes` 与迁移测试中自洽锁死。
3. **F46 不消耗 handler id**：仅用共享 `CART_BR`/`CART_BW`（id 0）；基线未列 F46 区间（230/231 归 F49）。
4. **op 27 `SetPrg2r`**：来自集成者 `fa6e37d`（`cherry-pick --no-commit` 无冲突移植为独立提交 `81e15f5`）；op 27 的变异闭合属于 `fa6e37d`，本批 16 条变异全部针对 8 族 Rust 状态机。F46 的 `power` 用 op 27 按 legacy 语句顺序精确发 `SetPrg2r(0x10,0x7000,0)` / `SetPrg2r(1,0x6000,0)`，不再用 `SetPrg4r` 变通。
5. **初值重放（F47 先例）**：F20（77 CRAM / 610 CROM）、F21（103 / KS7030 WRAM）、F46（malee WRAM）、F49（SB-2000 WRAM）在桥 `Init` 中对 legacy `FCEU_gmalloc*`/`FCEU_MemoryRand` 的 cell 调 `FCEU_MemoryRand(ptr,len,true)`；默认 `RAMInitOption=0` 全 0，与 Rust cell 零初值一致，非默认 option 也对齐 legacy。
6. **F49 旁路语义**：`$4027` PCM（`g_bus.write(0x4015,0x10)` + `(0x4011,V>>1)`）与 `$4033` 读应答（`X6502_IRQEnd(FCEU_IQFCOUNT)` + 返回 0xFF，其余 default `FCEU_printf("unk read: %04x\n",A)` 返回 0xFF）在 C++ thunk 实现（legacy 语义不经过 Rust 状态机）；Rust 对应写/读入口对 `$4027`/读恒为空 plan。`Close` 为 no-op（F19/F21 同款先例；Rust 上下文在下次 Init 释放；battery 缓冲由 `addSaveGameBuf` 注册）。
7. **legacy 怪癖逐字保留**：如 F19 13in1JY110 的 case 1→4 fallthrough、F44 `$5020` 单地址窗口与 `V & 7`、F45 锁存 `A & 0xFF` 且忽略 V、F49 Reset 只重置 preg/IRQa 不 Sync、F43 弱位 `0xF2 | (rand & 0x0D)`。
8. **未验证项**：未跑 CI / 发布流水线；未跑 `-L perf` 性能测试；未 push、未建分支、未触碰主树及其他 worktree；未重捕获任何 golden。
9. **行尾与构建提示**：映射 C++/测试/文档/共享 Rust 文件 CRLF；新 Rust 板文件 LF（`core.autocrlf=true`，index 为 LF）。Rust 源改动经 cmake 的 cargo 步骤重写 `src/rust/fceux11_rust.h` 会触发约 463 目标全量重编（兄弟 worker 并发时约 10–20 分钟）；修改共享文件后先手动 release cargo 更新生成头可避免 ninja 头竞态；同一 build 目录切勿并发启动两个构建脚本（exit 标记/日志文件会互相干扰）。
