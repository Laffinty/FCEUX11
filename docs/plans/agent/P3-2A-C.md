# P3 第 2 批·锚先行 worker C 交付文档（origF19 / origF20 / origF21 / origF40 / origF41）

> 角色：worker C（只做 legacy 侧锚捕获，**未迁移任何板、未改产品源码**）
> 工作树：`build/wt-p3c`（detached HEAD，基于 `72fb9e7`，无分支）
> 基线：`docs/plans/FCEUX11-mapper全量Rust迁移-P3-族划分与并行执行协议-2026-12-27.md`（r4）
> + `docs/plans/FCEUX11-mapper全量Rust迁移-P3-第2批执行基线-2026-12-29.md`
> 提交：本次单 commit（detached，无 push）：`test(mapper): capture P3-2A anchors for origF19/F20/F21/F40/F41`

## 一、稳定键 ↔ 当前族号 / 文件 / 步数

| 稳定键（文件名） | 当前族号 | legacy 板文件 | iNES / UNIF Init | golden | 步数 |
|---|---|---|---|---:|---:|
| **origF19** | F16 | `185.cpp`, `bmc13in1jy110.cpp` | iNES 181 / 185；UNIF `13in1JY110` | `tests/fixtures/golden_origF19_fingerprint.txt` | **71** |
| **origF20** | F17 | `77.cpp`, `ghostbusters63in1.cpp` | iNES 77；UNIF `Ghostbusters63in1` | `tests/fixtures/golden_origF20_fingerprint.txt` | **52** |
| **origF21** | F18 | `103.cpp`, `ks7030.cpp` | iNES 103；UNIF `KS7030` | `tests/fixtures/golden_origF21_fingerprint.txt` | **74** |
| **origF40** | F37 | `222.cpp` | iNES 222 | `tests/fixtures/golden_origF40_fingerprint.txt` | **39** |
| **origF41** | F38 | `471.cpp` | iNES 471 | `tests/fixtures/golden_origF41_fingerprint.txt` | **23** |

- 合计 **259 步**；门禁断言 **273 条** = 259 步 + 5 个族总数 + 9 个变体步数（`Passed: 273 / Failed: 0`）。
- 逐变体步数：
  - origF19：`ines_181 17` · `ines_185 20` · `unif_13in1JY110 34`
  - origF20：`ines_77 26` · `unif_Ghostbusters63in1 26`
  - origF21：`ines_103 39` · `unif_KS7030 35`
  - origF40：`ines_222 39`
  - origF41：`ines_471 23`

## 二、文件与锚来源（legacy 捕获，禁止重捕获）

- **捕获时源码基线**：legacy HEAD `72fb9e7`（detached worktree `build/wt-p3c`），补充锚时为任何迁移提交之前。
- **新增文件**：
  - `tests/f11qa/boards/mapper_p3c_anchor_probe.h`（GPL 头 + CRLF；公共入口驱动 + 快照/状态块摘要）
  - `tests/f11qa/boards/mapper_p3c_anchor_test.cpp`（GPL 头 + CRLF；9 个变体各起独立子进程，按 5 个稳定键读/比对 golden）
  - `tests/fixtures/golden_origF19_fingerprint.txt`（26139 bytes，CRLF）
  - `tests/fixtures/golden_origF20_fingerprint.txt`（20653 bytes，CRLF）
  - `tests/fixtures/golden_origF21_fingerprint.txt`（29258 bytes，CRLF）
  - `tests/fixtures/golden_origF40_fingerprint.txt`（15016 bytes，CRLF）
  - `tests/fixtures/golden_origF41_fingerprint.txt`（8776 bytes，CRLF）
- **只走公共入口**：`ResetCartMapping` / `SetupCartPRGMapping` / `SetupCartCHRMapping` → 公共 `Init`（`Mapper181_Init`/`Mapper185_Init`/`BMC13in1JY110_Init`/`Mapper77_Init`/`BMCGhostbusters63in1_Init`/`Mapper103_Init`/`UNLKS7030_Init`/`Mapper222_Init`/`Mapper471_Init`）→ `info.Power` / `info.Reset` → 固定写读序列（经 `GetWriteHandler`/`GetReadHandler`）→ `GameHBIRQHook()`（origF40/F41）→ `GameStateRestore(0)` → `FCEUSS_SaveMS`。
- **隔离**：每板/每个 UNIF 名称一个独立子进程（`--child <variant index>`）；Init 前清零 `GameHBIRQHook`/`GameHBIRQHook2`/`PPU_hook`/`GameStateRestore`/CPU map-irq hook、清零 CPU DB/scanline、`ResetExState`、`ResetCartMapping`、`SetReadHandler/SetWriteHandler(0,0xFFFF,nullptr)`、`RAMInitOption=0`。
- **UNIF**：直接调 Init 符号，**未造 .unf 夹具**（按基线要求）。
- **快照字段**：`p=`（20 个 CPU 2 KiB 页：`pNNNN` 主 PRG 页 / `wNNNN` chip 0x10 PRG 页 / `----` 未映射）、`pv=`（页首字节）、`c=`（8 个 PPU 1 KiB 页：`uNNNN` 用户 CHR 页 / `cXXXX` chip 0x10 CHR 原始偏移 / `----`）、`cv=`（页首两字节）、`m=`（4 nametable + PPUNTARAM + PPUCHRRAM）、`i=`（FCEU_IQEXT）、`r=`（21 个固定地址读回；CPU 页为空的入口输出 `--` 不调用 handler）、`x=`（chip 0x10 PRG mapping metadata `size:ram:m2:m4:m8:m16:m32:has_ptr`）、`y=`（chip 0x10 CHR metadata `size:ram:m1:m2:m4:m8:has_ptr`）、`k=`（state 步的 ex-state chunks，注册顺序；`<=32` 字节全 hex，`>32` 字节输出 `tag:len:fnv1a64:first16:last16`）。
- **捕获命令**（cwd = `tests/`，PATH 前置 vcpkg bin）：
  ```powershell
  $env:FCEUX11_MAPPER_P3C_CAPTURE="1"; & ..\..\wt-p3c-build\tests\fceux11_mapper_p3c_anchor_test.exe
  # captured 71 / 52 / 74 / 39 / 23 steps into fixtures/golden_origF*_fingerprint.txt
  ```
  非 capture 必须逐字通过；golden 不重捕获。
- **门禁命令**：`ctest --test-dir build/wt-p3c-build -R mapper_p3c_anchor_test --output-on-failure`（PATH 前置 `build/wt-p3c/vcpkg_installed/x64-windows/bin`）。

## 三、覆盖清单（逐变体）

### origF19（F16）
- **iNES 185**：hooks（`power=1;close=1;restore=1;reset=0`）、windows（`$8000-$FFFF` 写/读均 board handler）、power、`Sync185` 两分支全覆盖（`0x01/0x02/0x12/0xFF` → `setchr8(0)`；`0x13/0x04/0x10/0x00` → `setchr8r(0x10,0)`）、窗口别名写 `$8000/$FFFF/$9ABC/$C000`、PRG `setprg16(0,~0)`；`SetupCartCHRMapping(0x10, gmalloc 8192, ram=0)` 由 `y=2000:0:7:3:1:0:1` 与 DummyCHR 全 `0xff` 页字节钉住；`corrupt` → `StateRestore`（仅重放 CHR，PRG 被 corrupt 的 32K bank 保留）；`DREG` chunk 顺序/长度/字节（`DREG:1:03` 等）。
- **iNES 181**：`Sync181` 奇偶分支（`0x01/0x03/0xFF` → dummy；`0x02/0xFE/0x80/0x00` → user CHR）、窗口别名（`$BFFF/$FFFF`）、StateRestore、`DREG` chunk。
- **UNIF 13in1JY110**：`prgb[0..3]` 写（`$8000-$8003`）+ 无 case 写 `$8004`（仍 Sync）；`bank_mode & 7` 全部 0..7（含 case 1→4、case 5→2 的 fallthrough 有效映射；mode 6/7 无 case 保持前一次映射）；`bank_value`；`$D001` mirror 0/1/2/3/0xFF + fallthrough `$D002`；无 case `$D004/$E000`；StateRestore（mode 3 重建）+ mode 5 终态；chunks `BNM:1` / `BMV:1` / `PRGB:4`（顺序/字节）。

### origF20（F17）
- **iNES 77**：hooks（`power=1;close=1;restore=1`）、windows；`gmalloc CHRRAM 6144` + `SetupCartCHRMapping(0x10, 6144, ram=1)` 由 `y=1800:1:5:2:0:0:1` 钉住；latche 取值 `0x00/0x01/0x07/0x10/0x1F/0x80/0xF0/0xFF` 覆盖 `setprg32(latche&7)`、`setchr2(latche>>4)`（用户 CHR 2 KiB）；**`setchr2r(0x10,0x0800,2)` 的 2 KiB CHR 常量映射**（页 2/3 指向 CHRRAM+0x1000/0x1400）与 `setchr4r(0x10,0x1000,0)`（页 4..7 指向 CHRRAM+0/400/800/C00）全程可见；`PPUCHRRAM=0xFC`；通过 PPU 页 2..7 写入 CHRRAM（页首字节 + CRAM chunk hash 钉住）；StateRestore；chunks `CRAM:6144:<hash>:first16:last16` + `LATC:1`。
- **UNIF Ghostbusters63in1**：hooks（`power=1;reset=1;close=1;restore=1`）、windows；`gmalloc CROM 8192` + `SetupCartPRGMapping(0x10, 8192, ram=0)` 由 `x=2000:0:3:1:0:ffffffff:ffffffff:1` 钉住；even/odd 写（`$8000/$8001/$FFFF`）、reg0 bit5 分裂（`setprg16r` vs `setprg32r`）、bit6 mirror、bit7 bank、reg1 bit0 bank/bit1 CHR 分支；`banks[bank]={0,0,1,2}` 使 chip 1/2 未映射时页为 null（快照 `----`/`--`）；`bank==1` 的 `BMCGhostbusters63in1Read` 返回 CPU DB 路径；`setchr8r(0x10,0)` 在 CHR chip 0x10 未配置时为 no-op（CHR 映射保持）；reset 只清 regs 不清 bank、不 Sync（mapping 保持）；StateRestore；chunks `CROM:8192:<hash>:...` / `REGS:2` / `BANK:1`。

### origF21（F18）
- **iNES 103**：hooks、windows（5 个写窗口 + 读窗口 + 边界外无 case）；`gmalloc WRAM 16384` + `SetupCartPRGMapping(0x10, 16384, ram=1)` 由 `x=4000:1:7:3:1:0:ffffffff:1` 钉住；reg0 掩码 `V&0xf`、reg1 `(V>>3)&1` 与 `setmirror(reg1^1)`、reg2 bit4 else/branch（else：`$6000` WRAM + `$A000`/`$B000`/`$B800-$D000` chip0x10 页 + `$D800`；branch：`$6000=reg0` chip0 + `$A000=0xd` + `$C000=0xe`）；`$6000-$7FFF` 写 `WRAM[A&0x1FFF]`、`$B800-$D7FF` 写 `WRAM[0x2000+...]` 与读回；branch 映射 `$6000` 时仍写隐藏 WRAM、切回 else 可见（`0x5C`）；窗口边界外 `$9000/$B7FF/$D800`；StateRestore；chunks `WRAM:16384:<hash>:...` + `REG0/REG1/REG2`。
- **UNIF KS7030**：hooks、windows；`gmalloc WRAM 8192`（无 SetupCartPRGMapping；`x=0:0:...`）；Power `reg0=reg1=0xFF`；`$6000-$7FFF` 自定义读写三分支（`$6000-$6BFF` WRAM、`$6C00-$6FFF` CartBR/CartBW 到 `$C800` 映射、`$7000-$7FFF` CartBR/CartBW 到 `$B800` 映射，CartBW 因 chip0 `prg_ram=0` 为 no-op）；`$B800-$D7FF` 自定义读写三分支（`$B800-$BFFF`/`$CC00-$D7FF` WRAM、`$C000-$CBFF` CartBR/CartBW）；`$8000-$8FFF` `reg0=A&7`（写值忽略，含 `$8FFE/$8FFF`）、`$9000-$9FFF` `reg1=A&15`（含 `$9012/$9FFF`）；`$A000/$B7FF/$D800` 无 handler；StateRestore；chunks `WRAM:8192:<hash>:...` + `REG0/REG1`。

### origF40（F37）
- **iNES 222**：hooks（`power=1;restore=1;hb=1;reset=0`）、windows；Power 仅 `setprg16(0xC000,~0)`（不 Sync 寄存器）；全部写 case（`0x8000/9000/A000/B000/B002/C000/C002/D000/D002/E000/E002/F000`）+ `A&0xF003` 别名（`$8FF0/$AFF0/$9FF0/$BFF0`）+ 无 case `$B001`；mirror `mirr^1`；8 个 `setchr1` 页；**HBlank `M222IRQ`**：scanline<240 的 `-8` 与 >=240 的 `+4` 两分支（`set_scanline`），count 0xFD→hb 0xFE 立即触发、0x10 起点 229 次=237 静默 / 第 230 次=238 IRQ / 第 231 次饱和继续 IRQ；`IRQa=0` 静默；`$F000` 写清 IRQ line；无 case 写 `$F003` 仍触发 `Sync()`（corrupt 后重建映射）；`StateRestore`；chunks `IRQC:1` / `IRQA:1` / `PRG:2` / `CHR:8` / `MIRR:1`。

### origF41（F38）
- **iNES 471**：hooks（`power=1;reset=1;restore=1;hb=1`）、windows；Power→Reset `latch=0` + Sync；写窗口 `$8000-$FFFF` 令 `latch=A`（V 忽略）并用全地址覆盖 `0x8000/8001/803F/8040/80FF/8100/FF00/FFFF`（`setprg32` + `setchr8` 掩码）；每次写先 `IRQEnd`；`GameHBIRQHook` 触发 `IRQBegin`；Reset 重置 latch/Sync 但**保留 IRQ line**（`reset_keeps_irq`）；StateRestore；chunks `LATC:4`（小端 4 字节）。

## 四、变异表（2/2 实跑闭合：注入 → 红 → 还原 → 绿）

| # | 类型 | 注入 | 实测结果（红） | 还原后（绿） |
|---|---|---|---|---|
| **M1** | 探针步骤/写地址（测试侧） | `mapper_p3c_anchor_test.cpp` 185：`w(0x9ABC, 0x13)` → `w(0x9ABC, 0x01)` | 重编目标后运行：`EXIT=1`，`Passed: 272 / Failed: 1`，红项 `origF19/ines_185/w_9abc_13` | 还原该行 → 重编 → `EXIT=0`，`Passed: 273 / Failed: 0` |
| **M2** | 临时 legacy 行为（产品侧临时） | `src/boards/77.cpp`：`setchr2r(0x10, 0x0800, 2)` → `setchr2r(0x10, 0x0800, 0)` | 只重编 `fceux11_mapper_p3c_anchor_test`（boards 静态库 77.cpp.obj 重编 + 重链）：`EXIT=1`，`Passed: 250 / Failed: 23`，全部落在 `origF20/ines_77/*`（`power`、`state_power`、各 `w_*`、`ppu_w_*` 等） | 还原 `77.cpp`（`git diff --stat` 确认产品侧零残留）→ 重编 → `EXIT=0`，`Passed: 273 / Failed: 0` |

- 两条变异期间**均未重捕获 golden**；golden 全程冻结。
- 变异后 workflow 末态：产品源码与索引逐字一致（仅允许文件在 `git status` 中），目标测试 `ctest -R mapper_p3c_anchor_test` `1/1 Passed`。

## 五、门禁读数（精确）

| 门禁 | 命令/范围 | 结果 |
|---|---|---|
| worktree 构建 | `cmake --build build/wt-p3c-build --parallel 3`（vcpkg junction 已建） | 首次全量 1367 目标构建 **EXIT=0**（`build/p3c_build2.log`：`[156/157]` 后完成；此前修复探针参数遮蔽 `scanline` 后重跑） |
| 目标锚测试（capture） | `FCEUX11_MAPPER_P3C_CAPTURE=1 fceux11_mapper_p3c_anchor_test.exe`（cwd=`tests/`） | `EXIT=0`；`captured 71 / 52 / 74 / 39 / 23 steps` |
| 目标锚测试（校验） | `FCEUX11_MAPPER_P3C_CAPTURE=0 fceux11_mapper_p3c_anchor_test.exe` | **Passed: 273 / Failed: 0**；`RESULT: PASSED` |
| 目标 ctest | `ctest --test-dir build/wt-p3c-build -R mapper_p3c_anchor_test` | `1/1 Passed`；`EXIT=0`（还原后复核） |
| 全量门禁 | `ctest --test-dir build/wt-p3c-build -j 4 -LE perf --output-on-failure` | **100% tests passed, 0 tests failed out of 88**；`Total Test time (real) = 177.89 sec`；`CTEST_EXIT=0`（`build/p3c_ctest.log`） |
| Rust 锁测试 | `cargo test -p fceux11-mapper --lib`（worktree `src/rust`） | **317 passed; 0 failed**；`CARGO_EXIT=0` |
| 许可证 | `py -3 scripts/license_headers/check.py` | `scanned : 694` / `allowed (whitelist): 58` / `OK: every file carries GPL text or is whitelisted`；`LIC_EXIT=0` |
| EOL/头检查 | Python 逐字节统计 | 两个新 C++ 文件 GPL 头=True、CRLF-only（bare LF=0）；5 份 golden 与 CMakeLists CRLF-only |

注：全量 `ctest -LE perf`（88/88）在变异实验之前的未变异源码上运行；变异 M1/M2 还原后仅重编目标并复核目标测试与目标 ctest（源码逐字回到 ctest 时状态）。

## 六、共享文件追加项（仅追加，无产品改动）

| 文件 | 变更 | 说明 |
|---|---|---|
| `tests/CMakeLists.txt` | **追加 15 行**（在 `mapper_f48_test` 注册之后）：`fceux11_mapper_p3c_anchor_test` 可执行 + `add_test(NAME mapper_p3c_anchor_test ...)` | 唯一被修改的既有文件；仅追加，无删除/改写 |
| `tests/f11qa/boards/mapper_p3c_anchor_probe.h` | 新增 | 组级探针（GPL + CRLF） |
| `tests/f11qa/boards/mapper_p3c_anchor_test.cpp` | 新增 | 组级门禁（GPL + CRLF） |
| `tests/fixtures/golden_origF19_fingerprint.txt` | 新增 | 族独立 golden |
| `tests/fixtures/golden_origF20_fingerprint.txt` | 新增 | 族独立 golden |
| `tests/fixtures/golden_origF21_fingerprint.txt` | 新增 | 族独立 golden |
| `tests/fixtures/golden_origF40_fingerprint.txt` | 新增 | 族独立 golden |
| `tests/fixtures/golden_origF41_fingerprint.txt` | 新增 | 族独立 golden |

**未触碰**：`src/boards/*`、`src/rust/*`（含 `unif.rs` / `plan.rs` / `build.rs` / dispatch / 执行器）、`src/mapper_*`、A1 名单、`tests/tests.json`、既有测试/金标/其它族文件。

## 七、迁移需求清单（仅登记，未写入/未申请）

| 需要 | 值/说明 | 用途 |
|---|---|---|
| op kind | **无新增需求**；复用既有 1..25 + **26 `SetChr2r`**（origF20 的 77 `setchr2r(0x10,0x0800,2)` 已被锚观察） | 迁移时 77 必须使用 op 26，不得用 legacy 岛绕过 |
| 新 handler id | 基线预留：**210**（origF19）· **211..213**（origF20）· **214..224**（origF21）· **225**（origF40）· **226**（origF41）；本次**未申请、未写代码** | 集成者分配 |
| 板码 / UNIF sentinel | iNES 181/185/77/103/222/471 复用现有板码；UNIF `13in1JY110` / `Ghostbusters63in1` / `KS7030` 各需 1 个 sentinel（600..629 为基线预留区间）；本次**未写 `unif.rs`** | 迁移时落表 |
| byte-diff case | **无新增**（本锚为族级指纹；不新增 byte-diff case） | — |
| A1 名单 | **不改**（`222` 在 A1 名单内是基线登记项，迁移时由集成者复核注册状态） | — |
| 新测试 | `tests/f11qa/boards/mapper_p3c_anchor_test.cpp` + probe + 5 份 golden（已加，ctest 88→? 本 worktree 总计 89 含 1 perf，`-LE perf` 88/88） | 迁移后同一 golden 原样通过 |

## 八、Caveat（迁移前必读）

1. **op 26 仅作为既有能力被锚观察**：本次**未修改** `plan.rs` / `mapper_rust_exec.cpp` / dispatch / `unif.rs` / 任何产品源码；仅捕获 legacy 指纹。
2. golden 冻结了多处 legacy 既有怪癖，迁移必须逐字对齐而非"修正"：
   - 185/181 的 `StateRestore` 只重放 CHR（`Sync`），**不恢复 PRG**（corrupt 后的 PRG 映射保留）。
   - `bmc13in1jy110` 的 switch **fallthrough**（case 1→4、5→2）与 mode 6/7 无 case（Sync 不动）；写窗口外的地址仍触发 `Sync()`。
   - 77 的 `setchr2r(0x10,0x0800,2)` 为常量映射；`setchr4r(0x10,0x1000,0)` 常量映射；CHRRAM（chip 0x10）为 ram=1 且 `PPUCHRRAM=0xFC`；latche 高 4 位才驱动用户 CHR 2K 页。
   - `Ghostbusters63in1`：`banks[bank]={0,0,1,2}` 作为 **chip id** 传给 `setprg16r/32r`，chip 1/2 未配置 ⇒ 页为 null；`SetupCartPRGMapping(0x10, CROM 8192)` 的 PRG mask16/mask32 为 `0xFFFFFFFF`（无 clamp，`x=` 原样记录）；`setchr8r(0x10,0)` 因 CHR chip 0x10 未配置而 **no-op**；`Reset` 只清 `reg[0..1]`，不清 `bank` 也不 `Sync`。
   - 103：else 分支 `$6000` 映射 chip 0x10 WRAM、branch 分支映射 chip0 PRG（`reg0=V&0xf`）；写处理器 `M103RamWrite0` 即使在 branch 也直接写 WRAM；`$F000` 写 reg2 等边界已逐项钉死。
   - `KS7030`：`reg0/reg1` 由**写地址**决定（`A&7` / `A&15`），写值忽略；`CartBW` 对 chip0 因 `prg_ram=0` 为 no-op；Power 的 `~0` 截断到 mask。
   - 222：`$F000` 写会先 `Sync()`（写在 `0x8000-$FFFF` 的无 case 地址也会 Sync）；`IRQCount` 依 `scanline < 240` 做 `-8` 或 `+4`（写时）；`M222IRQ` 仅在 `IRQa!=0` 时自增，`>=238` 触发 `IRQBegin` 且不自动清 `IRQa`；写 `$F000` 调 `IRQEnd`。
   - 471：`latch=A`（全地址，非仅低位）、`Write` 先 `IRQEnd`；`Reset` 重置 mapping 但**不清 IRQ line**；`LATC` chunk 为 4 字节小端。
3. **子进程隔离**：9 个变体各自 `--child` 进程；不要合并到同一进程跑（legacy 文件级 static 会污染）。
4. **UNIF 不造 `.unf`**：`13in1JY110` / `Ghostbusters63in1` / `KS7030` 的锚走直接 Init 的族级指纹。
5. **golden 不可重捕获**：捕获只在 legacy HEAD `72fb9e7` 上完成；迁移后的同一份 golden 必须原样通过。
6. 变异实验曾临时改 `src/boards/77.cpp` 一行（M2）并已还原；`git status` 中产品源码零改动，目标测试与目标 ctest 在还原后复核通过。
