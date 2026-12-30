# P3 第 3 批 · 锚先行 worker B 交付（origH02 / origH03 / origH04 / origH05）

> worktree：detached `build/wt-b3b`（HEAD `23c226c`，无分支）· 构建目录 `build/wt-b3b-build`（与主树一致的空 `CMAKE_BUILD_TYPE`）
> 交付提交：本提交（`test(mapper): capture P3-3A anchors for origH02/origH03/origH04/origH05`，未 push）
> 只做 legacy 侧锚捕获：**未迁移任何板、未修改任何产品源码**（`git diff -- src` 为空）。
> 验证：构建 **EXIT=0** · `ctest -LE perf` **98/98** · `cargo test -p fceux11-mapper --lib` **547/0** · `-p fceux11-formats --lib` **171/0** · `-p f11qa` **200/0**（lib 185 + config_store 5 + pixbuf_pool 6 + state_facade 4）· license **EXIT=0**（scanned 706 / whitelist 58）· 探针非 capture **262/0** · 变异 **12/12** 闭环

---

## 一、稳定键 ↔ 当前生成器族号（r8 冻结）

> 文件名 / golden 键 / 探针表一律使用稳定键 `origHxx`；当前生成器族号只写在本表，不作文件名。

| 稳定键 | 当前族号 | legacy 板文件 | iNES / UNIF | 真实无锚文件 | golden | 场景 / 步数 |
|---|---|---|---|---|---|---:|
| **origH02** | F07 | `sc-127.cpp`, `famicombox.cpp` | iNES 35；UNIF `SSS-NROM-256` | `famicombox.cpp` | `tests/fixtures/golden_origH02_fingerprint.txt` | 2 / **66** |
| **origH03** | F08 | `15.cpp`, `edu2000.cpp` | iNES 15；UNIF `EDU2000` | `edu2000.cpp` | `tests/fixtures/golden_origH03_fingerprint.txt` | 2 / **45** |
| **origH04** | F26 | `164.cpp` | iNES 162 / 163 / 164 | — | `tests/fixtures/golden_origH04_fingerprint.txt` | 3 / **99** |
| **origH05** | F27 | `112.cpp` | iNES 112 | — | `tests/fixtures/golden_origH05_fingerprint.txt` | 1 / **39** |
| **合计** | | **5 个 legacy 板文件 / 8 个板**（8 个 `BoardKind`） | | 2 | 4 份 | **8 / 249** |

- 探针 `tests/f11qa/boards/mapper_b3b_anchor_probe.h`：`ScenarioDef` 表按稳定键分族，8 个 `BoardKind`。
- 组级测试 `tests/f11qa/boards/mapper_b3b_anchor_test.cpp`：拉取四个 `kFamilies` 文件逐 step 比对。
- 校验断言 = 249 步（label + snapshot 逐字）+ 13 条结构断言（`children_ok` 1 条 + 4 族 × 3 条：fixture 可读非空 / 场景数 / 步数）= **262 条断言**。
- **资源需求（留给迁移阶段，本 worker 不落任何资源）**见 §六。

---

## 二、锚来源与运行模型（legacy HEAD `23c226c`）

- **捕获环境**：当前 legacy 源码（worktree HEAD `23c226c`，产品源码未改）。四份 golden 全部为 legacy 侧冻结行为指纹。
- **捕获命令**（cwd = `tests`，仅在 legacy 上执行一次；非 capture 通过后才提交；提交后不得再捕获）：
  ```powershell
  $env:Path = 'D:\Documents\GitHub\FCEUX11\vcpkg_installed\x64-windows\bin;' + $env:Path
  $env:FCEUX11_MAPPER_B3B_CAPTURE='1'
  ..\..\build\wt-b3b-build\tests\fceux11_mapper_b3b_anchor_test.exe
  ```
- **非 capture 复跑**：同一 exe，`FCEUX11_MAPPER_B3B_CAPTURE=0`（或未设置）。
- **新增文件**：
  - `tests/f11qa/boards/mapper_b3b_anchor_probe.h`（GPL 头 + CRLF，849 行）— Driver + 8 场景固定写读/钩子序列
  - `tests/f11qa/boards/mapper_b3b_anchor_test.cpp`（GPL 头 + CRLF，329 行）— 子进程调度、四族 golden 比对、capture
  - `tests/fixtures/golden_origH02_fingerprint.txt` / `golden_origH03_fingerprint.txt` / `golden_origH04_fingerprint.txt` / `golden_origH05_fingerprint.txt`（CRLF，捕获后冻结）
- **隔离模型**：父进程以 `std::system` 拉起自身 `--scenario <name> --out <tmp>`，**每个场景独立子进程**（legacy 文件级 static 不跨板泄漏；`164.cpp` 的 162/163/164 共用 static 也因此互不污染）。子进程 `fceu11::Initialize()` 后：
  - `RAMInitOption = 0`；清零全局钩子 `GameHBIRQHook / GameHBIRQHook2 / PPU_hook / GameStateRestore / map_irq_hook`；`DB=0`；`scanline=0`；`X6502_IRQEnd(FCEU_IQEXT)`；`ResetExState(nullptr, nullptr)`；`ResetCartMapping()`；
  - `SetupCartPRGMapping(0, 4 MiB, 0)` / `SetupCartCHRMapping(0, 2 MiB, 0)`（PRG 2 KiB 页字节 `(((i>>11)&0xFF)^0x60)`；CHR 1 KiB 页字节 `(((i>>10)&0xFF)^0xA5)`）；
  - 只走公共入口：legacy `Init` → `Power` → `GetWriteHandler/GetReadHandler` 固定写读 → `GameHBIRQHook` → `Reset` → `GameStateRestore` → `FCEUSS_SaveMS`。
- **UNIF 名称处理**：未造 `.unf` 夹具、未写 `unif.rs`；`SSS-NROM-256` 直接调用 `SSSNROM_Init`、`EDU2000` 直接调用 `UNLEDU2000_Init`（与 loader 同源）录制族级指纹。
- **每步快照字段**（无空格，`;` 分隔）：
  - `p=` 20 个 CPU 2 KiB 页 `$6000-$FFFF` 的 `chip:2KiB页号`（`0:` PRG chip0 / `w:` WRAM chip0x10，超出探针缓冲为 `----`）；
  - `l=` 低 CPU 2 KiB 页 `$0800/$1000/$1800`（钉 famicombox `setprg2r` 窗口）；
  - `c=` 8 个 PPU 1 KiB 页 `$0000-$1FFF` 的 CHR 1KiB 页号（未映射为 `----`）；
  - `m=` 4 个 nametable 页 + `PPUNTARAM` + `PPUCHRRAM`；
  - `cr=` `CHRram[0..1]`（mapper 15 运行时 `SetupCartCHRMapping` ram flag 可见）；`i=` `FCEU_IQEXT` 电平；
  - `r=` 该场景稳定读表经**已安装读处理器**的返回值；`rv=` 显式读步返回值（`rd` 步）；
  - `k=` 板 savestate chunks 按 `AddExState` 注册顺序：`tag:size:payload`（≤32 字节全 hex）或 `tag:size:fnv1a64:first16:last16`（>32 字节，如 WRAM；保留顺序 / 长度 / 全字节校验）。
- **`init` / `power_hooks` 步**：`init` 记录 `pw/rs/restore/cpu/hb/hb2/ppu` 钩子标志 + 59 个探针地址上的读写处理器等价类（以首次出现顺序发字母，`-` 为 null）；`power_hooks` 在 `Power()` 之后重记同一摘要（验证板窗口安装）。

---

## 三、场景明细与覆盖（8 场景 / 249 步）

### origH02（2 场景 / 66 步）

| 场景 | Init / 关键设置 | 步数 | 覆盖要点 |
|---|---|---:|---|
| `h02_sc127` | `UNLSC127_Init`（iNES 35） | 41 | `$8000/$8001/$8002` prg8 寄存器（0x11/0x22/0x33）；`$D001` mirror 0↔1（`reg[3]^1`）；`$9000-$9007` 8 个 CHR 寄存器；`$9008/$8003/$FFFF` 写窗口内行为；`$7FFF` 经 `CartBW` 写 WRAM + 读回；`$5800` 保护读（`0x20`）；HBlank IRQ：未装载惰性 → `$C005=3`+`$C003=1` 三次递减触发 `FCEU_IQEXT` → `$C002` 清线 → count=0 立即触发 → 计数 2→1 中途 disarm 不触发 → count=1 触发；`state_writes` / `restore` / `state_after`（StateRestore 只重 Sync）；`after_reset`（Reset 只清 `IRQCount/IRQa`，`reg/chr` 文件级 static 保留）/ `state_reset` |
| `h02_famicombox` | `SSSNROM_Init`（UNIF `SSS-NROM-256`） | 25 | 低页 `$0800/$1000/$1800` 写（WRAM pages 0/1/2，`setprg2r`）+ `$6000/$7FFF`（WRAM bank1 = `w:4..7`）；`$8000` 写无操作；`$5000` 读（副作用 `regs[0]=0xff`）/`$5002` DIP/`$5003` attract/`$5007` selftest/`$5001` 零；低页/WRAM/PRG 读回；`state_writes` / `restore`（`Sync` 恢复低页映射、mirror 保留）/ `state_after`；`after_reset`（Reset 只清 `regs[1..6]`）/ `state_reset` |

### origH03（2 场景 / 45 步）

| 场景 | Init / 关键设置 | 步数 | 覆盖要点 |
|---|---|---:|---|
| `h03_m15` | `Mapper15_Init`（iNES 15） | 22 | `$8000` mode0（mirror/`$6000` WRAM prg8）、`$8001` mode1（low/high 位）、`$8002` mode2（0x2A/0xAA 高位）、`$8003`/`$8FFF`/`$FFFF` mode3（`SetupCartCHRMapping(...,0/1)` ram flag，`cr=` 与 `c=` 可见）；`$8000=0x40` mirror、`$8000=0x2A`+`$6000` WRAM 写读；`$8000` PRG 读；`state_writes` / `restore`（StateRestore 重放 `SetupCartCHRMapping`）/ `state_after`；`after_reset`（Reset 置 `latchea=0x8000`/`latched=0`，不调用 `SetupCartCHRMapping`，CHR mapping 保留）/ `state_reset` |
| `h03_edu2000` | `UNLEDU2000_Init`（UNIF `EDU2000`） | 23 | `$8000-$FFFF` 写：`reg&0x1F` → `setprg32`，`(reg&0xC0)>>6` → WRAM 32 KiB bank（0x05/0xC5/0x3F/0x54/0x14）；WRAM `$6000/$7FFF` 在 bank1/bank0 的隔离读写；`$8000` PRG 读；`state_writes` / `restore`（只 Sync，corrupt mirror 保留）/ `state_after`；**无 Reset** |

### origH04（3 场景 / 99 步，HBlank）

| 场景 | Init / 关键设置 | 步数 | 覆盖要点 |
|---|---|---:|---|
| `h04_m162` | `UNLFS304_Init`（iNES 162） | 28 | `$5000-$5FFF` 写 `reg[(A>>8)&3]`（地址别名 `$5400`→reg0、`$5F00`/`$5FFF`→reg3）；`reg[3]&7` 8 个 case（含 8→`&7` 掩码）驱动 `Sync3` prg32；`$4FFF` 窗外无操作；`$6000` WRAM 写读；`$8000` PRG 读；`state_writes` / `restore`（Sync3）/ `state_after`；**无 Reset** |
| `h04_m163` | `Mapper163_Init`（iNES 163，`GameHBIRQHook = M163HB`） | 47 | `$5101` 下降沿翻转 `trigger`（`laststrobe` 初值 1；连续同值保持）；`$5100 V==6` 特判 `setprg32(3)` 不走 reg 写；`$5200` reg0 / `$5000` reg1 / `$5300` reg2 / `$5100` reg3；`ReadLow` 读回 `$5100`（`reg[2]|reg[0]|reg[1]|reg[3]^0xff` 优先级）、`$5500`（trigger=0/1）、`$5000/$5200/$5300/$5600` 默认 4、`$6000/$8000`；HBlank `M163HB`：`reg[1]&0x80` 时 scanline 239→`setchr4(...,0)`、127→`setchr4(...,1)`，并覆盖 scanline 0/126/128/238/240 惰性；`$5000=0x82` 在 scanline 100/128 的 `!(reg[1]&0x80)&&scanline<128 → setchr8(0)` 条件分支；`state_writes` / `restore` / `state_after`；**无 Reset** |
| `h04_m164` | `Mapper164_Init`（iNES 164） | 24 | `Write` 的 `A&0x7300` 别名（`$5101`→0x5100、`$5500`→0x5100、`$5400/$5800/$5C00`→0x5000、`$5301`→0x5300）；`$5300` 写 reg[2] 不 Sync；`$5200` 写 reg[3] 并 Sync；`$4FFF` 窗外；reg 值 0x0F/0xFF 掩码；`$6000` WRAM 写读、`$8000` PRG 读；`state_writes` / `restore` / `state_after`；**无 Reset** |

### origH05（1 场景 / 39 步）

| 场景 | Init / 关键设置 | 步数 | 覆盖要点 |
|---|---|---:|---|
| `h05_m112` | `Mapper112_Init`（iNES 112） | 39 | `Power` 不调用 `Sync`（初态 `$8000-$BFFF` 与 CHR 全 `----`）；`$8000` cmd（0..7 + 0x08 掩码）、`$A000` 数据写 reg[0..7]、`$C000` bank、`$E000` mirror（`mirror^1`，含 0xFF 掩码）；`$4020-$5FFF` 写窗口挂同一 `M112Write` 但精确地址 dispatch（`$4020/$5FFF/$8001/$A001/$C001/$E001` 均无操作）；`$6000/$7FFF` WRAM 写读；`state_bank_ff`（立即取 state 钉 bank=0xFF 的 `BANK` chunk，见 §九 观测补洞）；`state_writes` / `restore`（StateRestore 调 Sync 含 mirror）/ `state_after`；**无 Reset** |

> 合计 249 step 记录（其中 `k=` 步 28、`rv=` 步 43）+ 13 条结构断言 = **262 条断言**（非 capture 实跑 262/0）。

---

## 四、golden 文件

| 文件 | 场景数 | steps | `k=` 步 | `rv=` 步 | 字节数 |
|---|---:|---:|---:|---:|---:|
| `tests/fixtures/golden_origH02_fingerprint.txt` | 2 | 66 | 8 | 17 | 14287 |
| `tests/fixtures/golden_origH03_fingerprint.txt` | 2 | 45 | 7 | 8 | 10115 |
| `tests/fixtures/golden_origH04_fingerprint.txt` | 3 | 99 | 9 | 14 | 22261 |
| `tests/fixtures/golden_origH05_fingerprint.txt` | 1 | 39 | 4 | 4 | 9017 |
| **合计** | **8** | **249** | **28** | **43** | **55680** |

- 版式：`#` 注释头（字段说明 + 捕获来源 HEAD `23c226c`）+ `scenes N` + 每场景 `scene <name> <steps>` + 每步 `  <label> <snapshot>`；父进程按 `<scene>_<label>` 展平比对。
- capture 只在 legacy 代码上执行；**迁移后不得重捕获**，只能逐字通过。

---

## 五、共享文件追加项（仅一处）

- `tests/CMakeLists.txt`：在 v2.0.8 r9 PATH 传播块**之前**追加 16 行（PATH 块必须保持在本文件所有 `add_test` 之后）：
  - `fceux11_add_test_executable(fceux11_mapper_b3b_anchor_test ...)`（依赖列 `f11qa/boards/mapper_b3b_anchor_test.cpp`、`f11qa/boards/mapper_b3b_anchor_probe.h`、`git_info_stub.cpp`）
  - `add_test(NAME mapper_b3b_anchor_test COMMAND fceux11_mapper_b3b_anchor_test WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})`
- **未触碰**：`src/` 下全部产品源码（`git diff -- src` 为空）、`src/boards/*`、`src/rust/*`、`mapper_cases/`、`tests.json`、`unif.rs`、`plan.rs`、handler id / op kind / UNIF 板码 / byte-diff case / A1 名单 / 既有测试与金标 / 版本号 / `CHANGELOG.md` / `AGENTS.md` / 主计划 / 协议 / 派活文档。

---

## 六、留给迁移阶段的资源需求（只列需求，**本 worker 未申请 / 未落任何资源**）

1. **handler id（按协议 r8「每桥表 × 方向」由集成者集中分配）**：本组 8 个板共需 **8 个自定义写处理器 + 3 个自定义读处理器 = 11 个 handler 槽位**（跨桥表可复用同一数字）：

   | 板（场景） | 写处理器 | 读处理器 |
   |---|---|---|
   | sc-127（`h02_sc127`） | `$8000-$FFFF` `UNLSC127Write`（全地址 decode，所有写都调 `Sync`） | `$5800` 单字节 `UNLSC127ProtRead`（返回 `0x20`） |
   | famicombox（`h02_famicombox`） | `$5000-$5FFF` `SSSNROMWrite`（legacy 写体为空操作） | `$5000-$5FFF` `SSSNROMRead`（case 0 读出时写 `regs[0]=0xff` 副作用；case 2/3/7 DIP 位） |
   | mapper 15（`h03_m15`） | `$8000-$FFFF` `M15Write` | — |
   | EDU2000（`h03_edu2000`） | `$8000-$FFFF` `UNLEDU2000HiWrite` | — |
   | mapper 162（`h04_m162`） | `$5000-$5FFF` `Write3`（`reg[(A>>8)&3]=V` 后 `WSync`） | — |
   | mapper 163（`h04_m163`） | `$5000-$5FFF` `Write2`（`$5101` 下降沿 + `$5100 V==6` 特判 + `A&0x7300`；`$5000` 分支内读 `scanline_ref()`） | `$5000-$5FFF` `ReadLow`（`A&0x7700`；`$5500` 读 `trigger`；默认返回 `4`） |
   | mapper 164（`h04_m164`） | `$5000-$5FFF` `Write`（`A&0x7300`） | — |
   | mapper 112（`h05_m112`） | `$4020-$5FFF` 与 `$8000-$FFFF` 两窗口挂**同一** `M112Write`（精确地址 `0x8000/0xA000/0xC000/0xE000` + cmd/data 状态机；其它地址无操作） | — |

2. **HBlank / IRQ / scanline 桥**：
   - `sc-127`：`GameHBIRQHook = UNLSC127IRQ` —— 递减 `IRQCount`、`IRQa` 与 `X6502_IRQBegin/IRQEnd(FCEU_IQEXT)`（golden 冻结 `i=` 电平序列、armed count=0 立即触发、disarmed 不触发）。
   - `famicombox`：`Init` 安装 `GameHBIRQHook = SSSNROMIRQHook`（函数体为空操作 ⇒ `init` 步 `hb=1`，调用无副作用；迁移保留空钩子语义）。
   - `mapper 163`：`GameHBIRQHook = M163HB` 读 `scanline_ref()==239/127` 并写 `setchr4`；且 `Write2` 写处理器内部读 `scanline_ref()`（`scanline<128` 条件 `setchr8(0)`）。迁移需要「HBlank 钩子读 scanline」+「板写处理器读 scanline」两条桥接能力（`h04_m163` 的 `hb_scan*` 与 `w5000_reg1_*` 已冻结）。
   - `mapper 162/164` 无 HBlank 钩子（`init` 步 `hb=0`）。
3. **UNIF-only 板码 / sentinel**：`SSS-NROM-256`（famicombox）与 `EDU2000`（edu2000）当前**无 sentinel**（协议 r8：sentinel `300..335` 与 `600..629` 已用满）⇒ 迁移阶段需**新申请 sentinel 区间**并落 `unif.rs`；iNES 35 / 15 / 162 / 163 / 164 / 112 沿用既有板码。
4. **mapper 15 的运行时 CHR 映射切换**：legacy `15.cpp` 写时按 mode3 分支调 `SetupCartCHRMapping(0, chr_ptr[0], 0x2000, 0)` / `(..., 1)`（ram flag 0/1）——影响 `cr=`（`CHRram[0..1]` 标志）与 `c=`（CHR 1KiB 页）。迁移需要能表达「整段 8 KiB CHR 映射 + 运行时切换 ram flag」的能力（探针已冻结 `w8003_mode3_ram0` / `w8fff_mode3` / `wffff_mode3` / `w8000_mode0_ram1`）。
5. **savestate chunk 标签 / 顺序 / 长度冻结**（golden `k=` 逐字比对，共 28 个 `k=` 步）：

   | 场景 | chunk 顺序与长度 |
   |---|---|
   | `h02_sc127` | `WRAM:8192` → `REGS:8` → `CHRS:8` → `IRQc:2` → `IRQa:2` |
   | `h02_famicombox` | `WRAM:16384` → `REGS:8` |
   | `h03_m15` | `WRAM:8192` → `AREG:2` → `DREG:1` |
   | `h03_edu2000` | `WRAM:32768` → `REG:1` |
   | `h04_m162` / `h04_m163` / `h04_m164` | `WRAM:8192` → `STB:1` → `TRG:1` → `REGS:8` |
   | `h05_m112` | `WRAM:8192` → `CMD:1` → `MIRR:1` → `BANK:1` → `REGS:8` |

6. **WRAM 分配 / 初始化**：`RAMInitOption=0` 下捕获（WRAM 全零初值已固化在 `WRAM` chunk 的 fnv1a64 哈希中）；沿用 mapper 0 迁移结论——Rust 侧只拥有分配、填充图案留给 C++ 侧（迁移时按本批约定执行）。
7. **op kind 预期**：本组写路径只用到 `setprg2r`（famicombox，op 27 已落地）/ `setprg8` / `setprg8r` / `setprg16` / `setprg32` / `setchr1` / `setchr2` / `setchr4` / `setchr8` / `setmirror` + 上述 handler/HBlank/状态桥——**预期无新 op kind**（由迁移者按实际桥表核实）。
8. **不新增** byte-diff case；不动 `mapper_cases/`、`tests.json`、A1 名单；本组 golden 迁移后**只可逐字通过，不得重捕获**。

---

## 七、实跑变异（12/12，注入→红→还原→绿，无残留）

> 基线：M1–M10 在 **248 步 / 261 断言**的探针修订版上实跑；M11 发现观测空洞后补一步 `state_bank_ff`，最终版为 **249 步 / 262 断言**，M11/M12 在该最终版上实跑（M1–M10 不针对 H05，新增步不影响其注入路径）。

| # | 变异（临时注入） | 类型 | 预期 | 实测（注入） | 实测（还原） |
|---|---|---|---|---|---|
| M1 | `mapper_b3b_anchor_probe.h` `h02_sc127` 的 `w(0x8000,0x11)`→`0x12` | 探针步骤 | 红 | `Passed: 230 / Failed: 31`（EXIT=1） | `261 / 0`，EXIT=0 |
| M2 | `src/boards/sc-127.cpp` `IRQCount = V`→`V + 1` | legacy 行为 | 红 | `Passed: 257 / Failed: 4`（EXIT=1） | `261 / 0`，EXIT=0；`git diff -- src` 为空 |
| M3 | `src/boards/famicombox.cpp` `setprg2r(0x10, 0x1000, 1)`→`2` | legacy 行为 | 红 | `Passed: 239 / Failed: 22`（EXIT=1） | `261 / 0`，EXIT=0；`git diff -- src` 为空 |
| M4 | `mapper_b3b_anchor_probe.h` `h03_m15` 的 `w(0x8001,0x2A)`→`0x2B` | 探针步骤 | 红 | `Passed: 260 / Failed: 1`（EXIT=1） | `261 / 0`，EXIT=0 |
| M5 | `src/boards/15.cpp` mirror `^ 1`→`^ 0` | legacy 行为 | 红 | `Passed: 242 / Failed: 19`（EXIT=1） | `261 / 0`，EXIT=0；`git diff -- src` 为空 |
| M6 | `src/boards/edu2000.cpp` WRAM bank `>> 6`→`>> 7` | legacy 行为 | 红 | `Passed: 249 / Failed: 12`（EXIT=1） | `261 / 0`，EXIT=0；`git diff -- src` 为空 |
| M7 | `mapper_b3b_anchor_probe.h` `h04_m163` scanline `127`→`126` | 探针步骤 | 红 | `Passed: 260 / Failed: 1`（EXIT=1） | `261 / 0`，EXIT=0 |
| M8 | `src/boards/164.cpp` `M163HB` scanline `127`→`126` | legacy 行为 | 红 | `Passed: 250 / Failed: 11`（EXIT=1） | `261 / 0`，EXIT=0；`git diff -- src` 为空 |
| M9 | `src/boards/164.cpp` `Sync3` case3 `reg[0] & 0xc`→`0xe` | legacy 行为 | 红 | `Passed: 259 / Failed: 2`（EXIT=1） | `261 / 0`，EXIT=0；`git diff -- src` 为空 |
| M10 | `src/boards/164.cpp` `M164 Write` `case 0x5100: reg[0]`→`reg[1]` | legacy 行为 | 红 | `Passed: 242 / Failed: 19`（EXIT=1） | `261 / 0`，EXIT=0；`git diff -- src` 为空 |
| M11 | `mapper_b3b_anchor_probe.h` `h05_m112` bank `0xFF`→`0xFE` | 探针步骤 | 红（初选假绿 ⇒ 见下） | 补 `state_bank_ff` 后：`Passed: 261 / Failed: 1`（EXIT=1） | `262 / 0`，EXIT=0 |
| M12 | `src/boards/112.cpp` `mirror = V & 1`→`(V & 1) ^ 1` | legacy 行为 | 红 | `Passed: 244 / Failed: 18`（EXIT=1） | `262 / 0`，EXIT=0；`git diff -- src` 为空 |

> **M11 观测空洞发现与修补**：初选 `h05_m112` bank `0xFF→0xFE` **未红**——bank bit0 不被 `Sync()` 使用（`(bank&0x10)<<4` 等只取 bit4..7），且旧 golden 只在 bank=0x50 步采样 chunk。已在探针 `w8000_cmd...`/`wc000_bank_ff` 之后新增 `snap("state_bank_ff", true)`（`h05_m112` 38→39 步，总数 248→249，断言 261→262），重捕获后 M11 红 261/1、还原 262/0。M1–M10 与 M12 均在最终版或修订版上复跑还原绿。

---

## 八、门禁读数（worktree 独立构建 + vcpkg PATH）

| 门禁 | 读数 |
|---|---|
| 构建 | `cmake --build build/wt-b3b-build --parallel 12` **EXIT=0**（空 `CMAKE_BUILD_TYPE`，与主树口径一致） |
| 目标测试非 capture | `fceux11_mapper_b3b_anchor_test.exe`（cwd `tests`，`FCEUX11_MAPPER_B3B_CAPTURE=0`）**Passed 262 / Failed 0，EXIT=0**（249 step + 13 结构断言） |
| `ctest -LE perf` | **98/98**（100% tests passed，0 failed，EXIT=0；含 `mapper_b3b_anchor_test`） |
| `cargo test -p fceux11-mapper --lib` | **547 passed / 0 failed**（EXIT=0） |
| `cargo test -p fceux11-formats --lib` | **171 passed / 0 failed**（EXIT=0） |
| `cargo test -p f11qa` | **200 passed / 0 failed**（lib 185 + config_store 5 + pixbuf_pool 6 + state_facade 4；EXIT=0） |
| license header check | `python scripts/license_headers/check.py`：scanned **706** / whitelist **58** / **EXIT=0** |
| EOL | 新增 C++（probe 849 行 / test 329 行）、`tests/CMakeLists.txt`（新增 16 行）全 CRLF；`git diff -- src` 为空 |

---

## 九、Caveat 与特殊 legacy 怪癖（golden 已冻结，迁移必须逐字保留）

1. **golden 不得重捕获**：四份 fixture 都是 legacy `23c226c` 行为冻结；迁移后同一 fixture 必须原样通过，不得改字段、不得用 capture 环境变量重录。
2. **构建环境备注**：初版本 worktree 构建目录为 `CMAKE_BUILD_TYPE=Debug`，与本次改动无关的既有测试 `crash_once_test` 在 Debug 运行时下 `--child --terminate` 挂起（180s 超时；主树同 commit 的既有空 build type 构建通过）；已把本 worktree 构建重配为与主树一致的空 `CMAKE_BUILD_TYPE` / 空 `CMAKE_CXX_FLAGS` 并全量重建，`ctest -LE perf` 全绿。未改动该测试或任何产品源码。
3. **legacy 怪癖**：
   - `sc-127.cpp`：`reg`/`chr` 为文件级 static，跨 `Power`/`Reset` 保留；`Reset` 只清 `IRQCount/IRQa`；所有写都走 `Sync`；`$C002` 清线；armed 且 `count==0` 的 HBlank 立即触发；`$5800` 读返回 `0x20`；`$7FFF` 经 `CartBW` 写 WRAM（非板写处理器）。
   - `famicombox.cpp`：`Sync` 把低页 `$0800/$1000/$1800` 映射到 WRAM pages 0/1/2（`setprg2r`）、`$6000` 映射 WRAM bank1（`w:4..7`）；WRAM 16 KiB；读 `$5000` 有副作用（`regs[0]=0xff`）；`Reset` 只清 `regs[1..6]`、保留 `regs[0]`/`regs[7]=ff`；`Sync`/`Power` 都不设 mirror，`StateRestore` 只 `Sync` ⇒ corrupt 后 mirror 保留（golden 固化 `m=00000f00` 语义）；`SSSNROMIRQHook` 为空钩子。
   - `15.cpp`：`Power`/`Reset` 置 `latchea=0x8000`/`latched=0`；写时 mode3 用 `SetupCartCHRMapping(...,0)` 否则 `(...,1)`；`Reset` 不调用 `SetupCartCHRMapping` ⇒ CHR mapping 保留；`Reset` 不重映射 `$6000`（corrupt 保留）。
   - `edu2000.cpp`：`Power` 设 `MI_0`；**无 Reset**；WRAM 32 KiB bank = `(reg&0xC0)>>6`，`setprg32(0x8000, reg&0x1F)`；`StateRestore` 只 `Sync`，corrupt mirror 保留。
   - `164.cpp`（162/163/164 共用文件级 static `laststrobe/trigger/reg/WRAM/WSync`）：
     - 162 `UNLFS304_Init`：`Write3` reg 索引 `(A>>8)&3`（别名 `$5400`→reg0、`$5F00/$5FFF`→reg3）；`reg[3]&7` 的 8 个 case（`8` 被 `&7` 归到 case0）驱动 `Sync3`；无 mirror、无 Reset；`Power3` 置 `reg[0]=3, reg[1]=0, reg[2]=0, reg[3]=7`。
     - 163 `Mapper163_Init`：`Power2` 置 `laststrobe=1`；`$5101` 下降沿翻转 `trigger`；`$5100` 且 `V==6` 特判 `setprg32(3)` 不走 reg 写；`ReadLow` 按 `A&0x7700`（`$5100` 返回 `reg[2]|reg[0]|reg[1]|reg[3]^0xff` 的 XOR 优先级、`$5500` 读 `trigger`/0、其它返回 `4`）；`M163HB` 在 `reg[1]&0x80` 时 scanline 239→`setchr4(...,0)`、127→`setchr4(...,1)`；`Write2` `$5000` 分支 `!(reg[1]&0x80) && scanline<128 → setchr8(0)`。
     - 164 `Mapper164_Init`：`Write` `A&0x7300` 别名（`$5101`→0x5100、`$5500`→0x5100、`$5400/$5800/$5C00`→0x5000、`$5301`→0x5300）；`$5300` 写 `reg[2]` 不 `Sync`；`$5200` 写 `reg[3]` 并 `Sync`；`Power` 置 `reg[1]=0xFF`。
     - 162/163/164 均无 `Reset`、均不设 mirror。
   - `112.cpp`：`Power` 不调用 `Sync` ⇒ 初态 `$8000-$BFFF` 与 CHR 全 `----`；`$4020-$5FFF` 写窗口挂同一 `M112Write` 但按精确地址 dispatch（`$4020/$5FFF/$8001/$A001/$C001/$E001` 均无操作）；`Sync` `setmirror(mirror^1)`；CHR bank 位段 `(bank&0x10)<<4` 等移位进 `setchr1/2`；`StateRestore` 调用 `Sync`（含 mirror）。
4. **`k=` 的 WRAM 编码**：>32 字节 chunk（WRAM）用 `tag:size:fnv1a64:first16:last16`（保持 fixture 有界；顺序 / 长度 / 全字节由哈希钉住），其余 chunk 全 hex。
5. **读回表的边界**：`read()` 对无处理器或 `CartBR` 空页短路返回 `0xEE`（避免解引用 null 页），捕获与迁移比对均以此为准；`r=` 只走已安装读处理器，不落引擎默认读处理器行为。
6. **UNIF 场景不是 `.unf` 装载测试**：按基线不造 `.unf`，UNIF 名称仅通过直接 Init 录制族级指纹；迁移后由集成者在 `unif.rs` 落 sentinel 时复用本族 golden。
