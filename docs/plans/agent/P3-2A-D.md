# P3-2A-D — UNIF-only 七族锚先行交付（origF03 / origF04 / origF43 / origF44 / origF45 / origF46 / origF49）

> 角色：Worker D（P3 第 2 批 · 锚先行）
> 工作树：`D:\Documents\GitHub\FCEUX11\build\wt-p3d`（detached worktree，基于 `72fb9e7`，无分支）
> 交付提交：锚 `test(mapper): capture P3-2A anchors for UNIF-only origF03/F04/F43/F44/F45/F46/F49`（未 push、未建分支、未改任何产品源码）
> 稳定键：所有锚/测试文件名使用原始协议族号 `origFxx`；当前生成器族号只写在 §一 映射表里
> 依据：协议 r4（§1.5 稳定键 / §四 交付物）、第 2 批执行基线 r1（§二 Worker D：UNIF-only 族级冻结指纹，不造 `.unf`）

---

## 一、族映射与交付物

| 稳定键 | 当前族号 | 板文件（`src/boards/`） | UNIF 板名 | Init 符号（`unif_bmap.h` 命中） | 场景数 | golden 步数 |
|---|---|---|---|---:|---:|
| `origF03` | F02 | `80013-B.cpp` / `ax5705.cpp` / `bb.cpp` / `bs-5.cpp` / `eh8813a.cpp` / `gs-2004.cpp` / `gs-2013.cpp` / `hp898f.cpp` | 80013-B / AX5705 / BB / BS-5 / EH8813A / GS-2004 / GS-2013 / HP898F | BMC80013B_Init / UNLAX5705_Init / UNLBB_Init / BMCBS5_Init / UNLEH8813A_Init / BMCGS2004_Init / BMCGS2013_Init / BMCHP898F_Init | 8 | **189** |
| `origF04` | F03 | `ks7016.cpp` / `ks7031.cpp` / `ks7057.cpp` / `le05.cpp` / `t-262.cpp` | KS7016 / KS7031 / KS7057 / LE05 / T-262 | UNLKS7016_Init / UNLKS7031_Init / UNLKS7057_Init / LE05_Init / BMCT262_Init | 5 | **105** |
| `origF43` | F40 | `rt-01.cpp` | RT-01 | UNLRT01_Init | 1 | **5** |
| `origF44` | F41 | `dream.cpp` | DREAMTECH01 | DreamTech01_Init | 1 | **15** |
| `origF45` | F42 | `novel.cpp` | NovelDiamond9999999in1 | Novel_Init | 1 | **17** |
| `origF46` | F43 | `malee.cpp` | MARIO1-MALEE2 | MALEE_Init | 1 | **12** |
| `origF49` | F44 | `sb-2000.cpp` | SB-2000 | UNLSB2000_Init | 1 | **35** |
| **合计** | | **18 板 / 18 场景** | | | **18** | **378** |

### 交付文件

| 文件 | 性质 | 说明 |
|---|---|---|
| `tests/f11qa/boards/mapper_p3d_anchor_probe.h` | 新增 | 族私有探针：18 场景表（key / family / UNIF 名 / Init 符号与函数指针）、逐板 `AddExState` 记录表、逐板读回地址表、`Driver`（双 2MiB PRG chip + 512KiB CHR chip 确定性填充、清钩子 + `ResetCartMapping()` + `SetupCartPRGMapping/CHRMapping` + Init，逐板驱动）、V2 savestate chunk 提取与摘要、`drive(scenario)` 全部步骤 |
| `tests/f11qa/boards/mapper_p3d_anchor_test.cpp` | 新增 | 父进程为每个场景拉起自身子进程（`--scenario N --out <tmp>`）后聚合；capture 模式写七份 golden，非 capture 模式逐字比对 |
| `tests/CMakeLists.txt` | 追加式 1 处 | 在 `unif_load_test` 块后追加 `fceux11_add_test_executable(fceux11_mapper_p3d_anchor_test ...)` + `add_test(NAME mapper_p3d_anchor_test ... WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})` |
| `tests/fixtures/golden_origF03_fingerprint.txt` | 新增 | 189 步（8 板） |
| `tests/fixtures/golden_origF04_fingerprint.txt` | 新增 | 105 步（5 板） |
| `tests/fixtures/golden_origF43_fingerprint.txt` | 新增 | 5 步（RT-01） |
| `tests/fixtures/golden_origF44_fingerprint.txt` | 新增 | 15 步（DREAMTECH01） |
| `tests/fixtures/golden_origF45_fingerprint.txt` | 新增 | 17 步（NovelDiamond9999999in1） |
| `tests/fixtures/golden_origF46_fingerprint.txt` | 新增 | 12 步（MARIO1-MALEE2） |
| `tests/fixtures/golden_origF49_fingerprint.txt` | 新增 | 35 步（SB-2000） |
| `docs/plans/agent/P3-2A-D.md` | 新增 | 本文档 |

**未改动**任何产品源码（`src/boards/*`、`src/rust/*`、`src/mapper_*`、`unif.rs`、`plan.rs`、`build.rs`、执行器、dispatch 全部零改动）；未写 `unif.rs` sentinel、未分配 handler/op、未新增 byte-diff case、未改既有测试/金标/其它族文件、未造 `.unf` 夹具。

---

## 二、锚捕获（legacy 侧先捕获）

- **捕获时点 / 代码**：迁移前 legacy 树，HEAD `72fb9e7`（detached worktree，无任何产品源码改动）。
- **捕获命令**（工作目录 = `tests/`，PATH 前置 vcpkg `debug\bin` 与 `bin`）：
  `FCEUX11_MAPPER_P3D_CAPTURE=1 ..\build\wt-p3d-build\tests\fceux11_mapper_p3d_anchor_test.exe`
  → 七行 `captured N steps into fixtures/golden_origFxx_fingerprint.txt`，EXIT=0。
- **捕获读数**：`origF03=189, origF04=105, origF43=5, origF44=15, origF45=17, origF46=12, origF49=35`（合计 **378 步**）。
- **非 capture 复跑**（同一 legacy 二进制，测试逐字读 golden 比对）：
  - `origF03: 189 steps, 0 mismatches`；`origF04: 105 steps, 0 mismatches`；`origF43: 5, 0`；`origF44: 15, 0`；`origF45: 17, 0`；`origF46: 12, 0`；`origF49: 35, 0`
  - `Passed: 393 / Failed: 0 / RESULT: PASSED`，EXIT=0。
  - 断言构成：1（全部子进程产出步骤）+ 7 族 ×（fixture 可读 + 步数一致）= 15 条族级断言 + 378 条逐字步骤断言 = **393**。
- **迁移后纪律**：同一批 golden 原样通过、**不得重捕获**（capture 开关只在迁移前 legacy 侧使用一次；非 capture 路径不写任何 fixture 文件）。

### 运行模型（隔离）

- 每块板 / 每场景一个**独立子进程**（`std::system` 拉起自身 `--scenario N --out <tmp>`，模板同 `mapper_f01_test.cpp` 的引号模式）；子进程 `fceu11::Initialize()` 后由 `Driver::setup_and_init` 清全局钩子（`GameHBIRQHook/GameHBIRQHook2/PPU_hook/GameStateRestore/...`），并 `ResetCartMapping()` + `SetupCartPRGMapping(0,...)/(1,...)` 与 `SetupCartCHRMapping(0,...)`，再调用该板 public Init 符号——顺序与 `unif_load.cpp` 的加载流程一致（bus 设置 → Init → 钩子 → Power → 固定 CPU 写序列）。
- 子进程结果写到 `p3d_anchor_tmp_<key>.txt`，父进程读入、聚合后删除；父进程按族聚合后与 `fixtures/golden_origFxx_fingerprint.txt` 逐字比对（label 与 snapshot 都必须相等）。
- 探针自带 2MiB 双 PRG chip（chip 0/1）与 512KiB CHR chip（chip 0）的**确定性字节填充**，因此 `p=`/`c=` 记录的是 `chip:offset`（而非运行时字节内容），避免不同板 WRAM 形状差异。

---

## 三、探针覆盖模型（快照字段与逐板步数）

### 3.1 单步快照字段（每个步骤一行，字段固定顺序）

| 字段 | 含义 |
|---|---|
| `p=` | 20 个 CPU 2KiB 页（`$6000-$FFFF`，index 12..31）的归属：`chip:offset` 或 `----`（未映射） |
| `c=` | 8 个 PPU 1KiB 页（`$0000-$1FFF`）归属：`chip:offset` |
| `m=` | 4 个 nametable 页（0/1/x）+ `PPUNTARAM`（十六进制） |
| `i=` | `IRQlow & (FCEU_IQFCOUNT|FCEU_IQEXT)`（4 位十六进制） |
| `x=` | PRG chip 元数据：chip 00 / 01 / 10 的 `size:ram:mask2..32`（证明 SetupCartPRGMapping 尺寸与掩码） |
| `r=` | 逐板读回地址表：经已安装读处理器读出的字节（`--` 表示该地址为默认处理器） |
| `s=` | 探针 spy 日志（`$4011/$4015` 写观察；未触发时为 `none`） |
| `k=` | 仅 state 步：V2 savestate 中 `SFMDATA`（chunk 0x10）的 `AddExState` 记录，按注册顺序 `tag:len:payload`（≤64B 全 hex；>64B `fnv64:head16:tail16`；无记录时 `NONE`；短标签 "L1" 按 2 字节 + NUL 匹配） |
| `w=` / `q=` | 仅个别板额外字段：rt01 弱位读字节（`w=`，4 字节 hex）；sb2000 `$4033` 读返回值（`q=`） |

每场景开头另有 `hooks_init`（power/reset/close/restore 及 cpu/hb/hb2/ppu 钩子标志 + 写/读窗口位图 + chip 元数据）与 `hooks_power`（Power 后的写/读窗口位图）两步。

### 3.2 逐板场景与步数

| 家族 | 场景 key | 步数 | 驱动覆盖要点 |
|---|---|---:|---|
| origF03 | `80013B` | 19 | Power/Reset/hooks；`$8000` bios 写两分支（`rom_mode&2` 走 chip1/bios，否则 chip0/rom 低 7 位）、`$A000`/`$C000`/`$E000`/`$BFFF`/`$9FFF`/`$FFFF` 的 rom_mode/mirror/bios 位、StateRestore、Reset 后再写、chunks（BREG/RREG/RMODE） |
| origF03 | `ax5705` | 37 | 写字节位 scrambling（prg/abr）、8 个 CHR 寄存器、mirror、`$C000/:E000` 固定 `~1/~0`、窗外写 noop、StateRestore、chunks（IRQC/IRQA/PRG/CHR/MIRR） |
| origF03 | `bb` | 16 | 写 reg/mirror/bank、`$8000/$FFFF` 边界、StateRestore、chunks |
| origF03 | `bs5` | 35 | PREG/CREG 4 个寄存器的 gate 位、Alias（`A&0x18`）、dip_switch 两段（Reset 递增 dip 并清 `reg_prg=~0`）、窗外写 noop、StateRestore、chunks（PREG/CREG） |
| origF03 | `eh8813a` | 19 | latch-once（`addrlatch&0x100`）写时序、读重定向（`addrlatch&0x40` 时 `A=(A&0xFFF0)+hw_mode`）、Reset（hw_mode+1）、StateRestore、chunks（ADRL/DATL/HWMO） |
| origF03 | `gs2004` | 19 | `setprg8r(1,0x6000,0)`、`setprg32(0x8000,reg)`、mirror、Reset 只设 `reg=~0` **不 Sync**（观察映射保持旧值）；StateRestore、chunks（REGS/MIRR） |
| origF03 | `gs2013` | 18 | `setprg8r(0,0x6000,~0)`、`setprg32r((reg&8)>>3,0x8000,reg)`、mirror、Reset 不 Sync；StateRestore、chunks（REGS/MIRR） |
| origF03 | `hp898f` | 26 | 双写窗口（`A&0x6000==0x6000` ⇒ `$6000-$7FFF` 与 `$E000-$FFFF`）、index `(A&4)>>2`、`$8000/$A000/$C000` 窗外、StateRestore、chunks（REGS） |
| origF04 | `ks7016` | 20 | `switch(A & 0xD943)` 的 `0xD943/0xD903` 两 case、mask `A&0x30`、Power `preg=8`、StateRestore、chunks（PREG） |
| origF04 | `ks7031` | 19 | `reg[(A>>11)&3]=V`、`setprg2(0x6000..0x7800)` + 固定 `0x8000..0xF800`（15..0）、StateRestore、chunks（REGS） |
| origF04 | `ks7057` | 34 | `switch(A & 0xF003)`、PRG 8 寄存器 + MIRR、无 GameStateRestore、Reset 仅 Sync、chunks（PRG/MIRR） |
| origF04 | `le05` | 11 | `setprg2r(0,0xE000..0xF800,0)`、`setprg8r(1,0x6000..0xC000, 3/0/1/2)`、无 Restore/Reset、chunks（CHR） |
| origF04 | `t262` | 21 | BANK/BASE/LOCK/MIRR/MODE：Power/Reset 不清 mirr、lock 位 `A&0x2000`、`base=((A&0x60)>>2)|((A&0x100)>>3)`、Reset 部分字段不 Sync、StateRestore、chunks |
| origF43 | `rt01` | 5 | 无 AddExState（`k=NONE`）、无 Reset/Restore；Power 的 `setprg16(0x8000,0)/setprg16(0xC000,0)`、`setchr2` 全 0、读 handler `UNLRT01Read`；弱位区间 `[0xCE80,0xCF00)` 与 `[0xFE80,0xFF00)`（`0xF2 | (xoroshiro128plus_next() & 0x0D)`，探针在弱位读前显式 `xoroshiro128plus_seed(0x12345678u)` 固定共享 PRNG 序列并记录 4 个字节 `w=`） |
| origF44 | `dream` | 15 | 写窗口仅 `$5020`（其余 noop）、Sync `setprg16(0x8000,latche); setprg16(0xC000,8)`（不碰 `$6000`）、StateRestore、chunks（LATC） |
| origF45 | `novel` | 17 | Power=NovelReset（装写/读 handler、`setprg32(0)/setchr8(0)`）；写 `latch=A&0xFF` ⇒ `setprg32(0x8000,latch&3); setchr8(latch&7)`；StateRestore（DoNovel）；chunk 为短标签 `L1`（**AddExState 分配 3 字节而 SubWrite 写 4 字节，第 4 字节为堆垃圾**，故探针按前 2 字节 + NUL 匹配、golden 统一记 `L1`） |
| origF46 | `malee` | 12 | Init：`FCEU_MemoryRand(WRAM,2048,true)` + `SetupCartPRGMapping(0x10,WRAM,2048,1)` + `AddExState(WRAM,2048,0,"WRAM")`（唯一 chunk）；Power：`setprg2r(0x10,0x7000,0)`、读 `0x6000-0x67FF / 0x7000-0x77FF / 0x8000-0xFFFF` CartBR、写 `0x7000-0x77FF` CartBW、`setprg2r(1,0x6000,0)`、`setprg32(0x8000,0)`、`setchr8(0)`；非写窗口（`$6000/$6800/$7800`）验证不落 WRAM；chunks（WRAM 2048 → fnv64 + head/tail） |
| origF49 | `sb2000` | 35 | Init：WRAM 512KiB（`FCEU_gmalloc_unique`）+ `SetupCartPRGMapping(0x10,WRAM,524288,1)` + `AddExState(WRAM,524288,0,"WRAM")` 先于 `AddExState(&StateRegs,...,"PREG")`（PREG8/IRQA1/IRQC2/IRQL2）；`Close`/`Reset` 已装；Power=PCM/IRQ/handlers + Sync（`setprg8r(0x10,0x6000,0)`、preg bit7 ? `setprg4r(0x10,0x8000+i*0x1000,preg&0x7f)` : `setprg4(0x8000+i*0x1000,preg&0x7f)`、`setprg16(0xC000,1)`）；`$4027` → spy 观察 `$4015=0x10` 与 `$4011=V>>1`；`$4032` → `IRQa &= ~V`；`$4040-$4047` → `preg[A&7]=V; Sync`；读 `$4020-$5FFF`：`$4033` → `X6502_IRQEnd(FCEU_IQFCOUNT)` 返回 `0xff`（探针手动置 `IRQlow |= FCEU_IQFCOUNT|FCEU_IQEXT` 后读，观察 FCOUNT 被清、EXT 保留），其余 default 打印 `unk read` 返回 `0xff`（`$4034` 记录 `q=ff`）；写窗口 `0x4020-0x5FFF` UNLSB2000Write、`0x6000-0x7FFF`/`0x8000-0xBFFF` CartBW、`0xC000+` 默认；**Reset 只设 preg=0..7、IRQa=0，不 Sync、不装 handler**（探针捕获 reset 后映射/窗口保持旧值） |
| | | **378** | |

说明：`rt01` 的弱位读依赖全局 PRNG 状态，探针在弱位读步前显式 `xoroshiro128plus_seed(0x12345678u)`（该函数为全局非 static，见 `src/fceu.cpp`），使 4 个弱位读字节可复现（golden：`w=f6fbf7f2`）；`sb2000` 的 `$4027` 分支通过探针在 `$4011/$4015` 自装 spy handler 观察（`Initialize()` 不调用 `FCEUSND_Power`，无 APU handler），不依赖 APU 内部状态。

---

## 四、变异体验证（3/3 实跑闭合；全部为测试/探针/金标侧变异，未改产品源码）

| # | 注入点 | 注入内容 | 预期 / 实跑读数 | 结果 |
|---|---|---|---|---|
| M1 | 探针 `mapper_p3d_anchor_probe.h` `drive()` 的 80013-B 首写步 | `w(0x8000, 0x03)` → `w(0x8000, 0x02)` | 预期 `origF03` 变红；实跑 `origF03: 189 steps, 1 mismatches`（FAIL`: origF03/80013B_w_8000_bios03`），`Passed: 392 / Failed: 1 / RESULT: FAILED`，EXIT=1（重编目标 3 步） | 红 → 还原重编 → `Passed: 393 / Failed: 0 / RESULT: PASSED` EXIT=0 |
| M2 | 探针 `snapshot()` 的 state chunk 捕获 | `if (with_chunks)` → `if (false && with_chunks)`（state 步失去 `k=` 记录） | 预期所有 state 步变红；实跑 `origF04: 12 mismatches`、`origF43: 1`、`origF44: 2`、`origF45: 2`、`origF46: 2`、`origF49: 3`（含 `origF03` 合计 43），`Passed: 350 / Failed: 43 / RESULT: FAILED`，EXIT=1 | 红 → 还原重编 → `Passed: 393 / Failed: 0` EXIT=0 |
| M3 | 金标 `tests/fixtures/golden_origF49_fingerprint.txt`（不重编，仅篡改一字） | `sb2000_w_4027_ff` 步 `s=4015:10,4011:7f` → `...7e` | 预期 `origF49` 变红；实跑 `origF49: 35 steps, 1 mismatches`（FAIL: origF49/sb2000_w_4027_ff），`Passed: 392 / Failed: 1 / RESULT: FAILED`，EXIT=1 | 红 → 还原 → `Passed: 393 / Failed: 0` EXIT=0（SHA256 `BE820155820DF97AD712786018A5C90625E6C5B59DC68F2B401E3F75391E6F1F`） |

最终无残留变异：M1/M2 探针已逐字还原并重编；M3 金标已逐字还原（SHA256 核对）；失败后运行的是既有已捕获 golden，**未重捕获**。

---

## 五、门禁读数（最终树实测）

| 门禁 | 读数 |
|---|---|
| 构建（`cmake --build wt-p3d-build --parallel 3`） | EXIT=0（全量构建完成；仅生成/编译，无产品源码改动） |
| 目标测试（非 capture 直接运行） | `Passed: 393 / Failed: 0 / RESULT: PASSED`，EXIT=0 |
| `ctest -LE perf`（含新 `mapper_p3d_anchor_test`） | **100% tests passed, 0 tests failed out of 88**（EXIT=0；`Test #42: mapper_p3d_anchor_test ... Passed 4.96 sec`；Total Test time 225.12 sec） |
| `cargo test -p fceux11-mapper --lib` | **317 passed; 0 failed; 0 ignored**（finished 13.95s） |
| 许可证头检查（`py scripts/license_headers/check.py`） | `scanned : 694 / allowed (whitelist): 58 / OK`，EXIT=0 |

---

## 六、迁移交接观察（仅登记事实，不构成本阶段改动；不影响任何产品源码）

1. **稳定键**：七族均无 iNES 板号、无 `.unf` 夹具 ⇒ 迁移后仍用本族 golden 原样比对；不得重捕获，也不得新增/删除步骤。
2. **不调用 FCEUSND_Power**：探针在 `fceu11::Initialize()` 后未跑 `PowerNES`，故 sb-2000 的 `$4027` 分支通过探针 spy 观察，不依赖 APU handler 是否安装（`s=` 字段恒为探针观察结果）。
3. **短标签 `L1`**：novel 的 `AddExState(...,1,"L1")` 有 4 字节 tag 但仅分配 3 字节 ⇒ 第 4 字节是堆垃圾；探针按前 2 字节 + NUL 匹配，迁移后 cells 只须保证 tag/len/payload 与原行为一致；golden 中统一显示 `L1:1:<byte>`。
4. **Reset 不 Sync 的板**：gs-2004、gs-2013、sb-2000、t-262（部分字段）的 Reset 不调用 Sync，探针步骤记录了 reset 后映射保持旧值直到下次写；迁移时重置语义须保持一致。
5. **ks7057 / le05 无 GameStateRestore**：探针按 board 实际钩子记录 `restore=0`，不调用 restore；ks7057 有 Reset（仅 Sync）。
6. **WRAM 大块**：malee 2048B（`chip 0x10`）与 sb-2000 512KiB（`chip 0x10`）的 `AddExState(WRAM,...)` 是**首个** chunk，chunk 摘要为 `fnv64:head16:tail16`；sb-2000 的 `StateRegs` 是聚合 8 字节 PREG + 1 + 2 + 2 字节（`PREG:8 / IRQA:1 / IRQC:2 / IRQL:2`）且**顺序在 WRAM 之后**。
7. **rt-01 弱位读**：`xoroshiro128plus_seed(0x12345678u)` 在探针弱位读步前显式调用以固定共享 PRNG；迁移后若 PRNG 调用路径/次数变化，golden 的 `w=` 会逐字暴露差异（这是有意保留的断言）。
8. **资源预留**：按第 2 批基线（§三），本七族对应 handler 区间 `155..163`（origF03）/ `164..168`（origF04）/ `227`（origF43）/ `228`（origF44）/ `229`（origF45）/ `230..231`（origF49；origF46 未列区间，由集成者确认）、op 26 已就位、sentinel 板码 `600..629` 已预留但**未写 `unif.rs`**；本锚先行阶段未申请/未分配任何资源。

---

## 七、限制与未决

- 探针读回表（`r=`）、写序列与 `$4011/$4015` spy 为本阶段设计的**族级行为采样**，不是完整硬件语义验证；迁移后仍需 Rust 单测补齐内部状态机断言（按各迁移 worker 的需求清单与变异体）。
- 本阶段不写 `.unf` 夹具、不改 `unif.rs` sentinel、不改 `tests.json`、不改 A1 名单；审计/UNIF 计数在迁移阶段才变化。
- 未执行 push（按铁律：只在 detached worktree 内 `git add`/`git commit`，不建分支、不 push、不改主树或其它 worktree）。
