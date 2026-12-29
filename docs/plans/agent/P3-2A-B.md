# P3 第 2 批·锚先行 worker B 交付（origF11 / origF12 / origF14）

> worktree：detached `build/wt-p3b`（HEAD `72fb9e7`，无分支）· 构建目录 `build/wt-p3b-build`
> 交付提交：本提交（`test(mapper): capture P3-2A anchors for origF11/F12/F14`，未 push）
> 只做 legacy 侧锚捕获：**未迁移任何板、未修改任何产品源码**（`git diff -- src` 为空）。

## 一、稳定键 ↔ 当前族号

| 稳定键 | 当前生成器族号 | legacy 板文件 | iNES / UNIF | 真实无锚文件 | golden | 场景 / 步数 |
|---|---|---|---|---|---|---:|
| **origF11** | F09 | `28.cpp`, `01-222.cpp`, `bonza.cpp`, `225.cpp`, `228.cpp` | iNES 28/132/172/173/216/225/255/228；UNIF `22211`（复用 132，仅记录） | `bonza.cpp`, `225.cpp`, `228.cpp` | `tests/fixtures/golden_origF11_fingerprint.txt` | 9 / **215** |
| **origF12** | F10 | `inlnsf.cpp`, `235.cpp`, `8157.cpp`, `bmc70in1.cpp` | iNES 31/235；UNIF `8157`, `70in1`, `70in1B` | `235.cpp`, `8157.cpp`, `bmc70in1.cpp` | `tests/fixtures/golden_origF12_fingerprint.txt` | 7 / **160** |
| **origF14** | F12 | `117.cpp`, `183.cpp`, `tf-1201.cpp` | iNES 117/183；UNIF `TF1201` | `tf-1201.cpp` | `tests/fixtures/golden_origF14_fingerprint.txt` | 3 / **150** |

文件名全部使用稳定键 `origFxx`，不写当前重算的 F 编号。

## 二、锚来源与运行模型（legacy HEAD `72fb9e7`）

- **捕获环境**：当前 legacy 源码（worktree HEAD `72fb9e7`，产品源码未改）。golden 全部为 legacy 侧冻结行为指纹。
- **捕获命令**（非 capture 成功后才提交；提交后不得再捕获）：
  ```powershell
  cd tests
  $env:FCEUX11_P3B_ANCHOR_CAPTURE = "1"
  ..\..\build\wt-p3b-build\tests\fceux11_mapper_p3b_anchor_test.exe
  ```
  非 capture 复跑：`..\..\build\wt-p3b-build\tests\fceux11_mapper_p3b_anchor_test.exe`（工作目录 `tests`，vcpkg bin 在 PATH 上）。
- **新增文件**：
  - `tests/f11qa/boards/mapper_p3b_anchor_probe.h`（GPL 头 + CRLF）— Driver + 19 场景固定写读/钩子序列
  - `tests/f11qa/boards/mapper_p3b_anchor_test.cpp`（GPL 头 + CRLF）— 子进程调度、三族 golden 比对、capture
  - `tests/fixtures/golden_origF11_fingerprint.txt`（215 步，其中 27 步带 `k=`）
  - `tests/fixtures/golden_origF12_fingerprint.txt`（160 步，其中 23 步带 `k=`）
  - `tests/fixtures/golden_origF14_fingerprint.txt`（150 步，其中 47 步带 `k=`）
- **隔离模型**：父进程以 `std::system` 拉起自身 `--scenario <name> --out <tmp>`，**每个场景独立子进程**（legacy 文件级 static 不跨板泄漏）。子进程 `fceu11::Initialize()` 后：
  - 清零全局钩子 `GameHBIRQHook / GameHBIRQHook2 / PPU_hook / GameStateRestore / map_irq_hook`；
  - `X6502_IRQEnd(FCEU_IQEXT)`、`DB=0`、`scanline=0`、`ResetCartMapping()`；
  - `SetupCartPRGMapping(...)` / `SetupCartCHRMapping(...)`（2 MiB PRG 缺省 / 1 MiB CHR；235 与 8157 按场景用更小 PRG 或 chip1 分裂 ROM）；
  - 只走公共入口：`MapperXX_Init` / `UNLxx_Init` → `Power` → `GetWriteHandler/GetReadHandler` 固定写读 → `GameHBIRQHook`（origF14）→ `Reset` → `GameStateRestore` → `FCEUSS_SaveMS`。
- **每步快照字段**：
  - `p=` 20 个 CPU 2 KiB 页 `$6000-$FFFF` 的 `chip:2KiB页号`（不在探针缓冲则 `----`）；
  - `c=` 8 个 PPU 1 KiB 页 `$0000-$1FFF` 的 `CHR 1KiB 页号`；
  - `m=` 4 个 nametable 页（0/1/x）+ `PPUNTARAM`；
  - `i=` `FCEU_IQEXT` 电平；`d=` CPU DB 字节；
  - `r=` 该场景读地址表上经**已安装读处理器**的返回值（全部命中板处理器 / CartBR，不落引擎默认）；
  - `k=`（state 步）板 savestate chunks 按 `AddExState` 注册顺序的 `tag:hex`（固定顺序 / 长度 / 字节，三族 `:MISS` 计数均为 0）。
- **另有两个独立步骤**：`init`（Init 安装的钩子标志 `power/reset/restore/cpu/hb/hb2/ppu`）；`windows_post`（Power 之后 16 个代表地址的读写窗口是否非默认，以 `GetWriteHandler(0)/GetReadHandler(0)` 为基准比较函数指针不等）。
- **UNIF 名称处理**：**未造任何 `.unf` 夹具、未写 `unif.rs`**；UNIF 名称直接调用其 Init（与 loader 同源）录制族级指纹：
  - `22211` → `UNL22211_Init`（与 iNES 132 同入口，单独场景 `f11_unif22211` 记录）；
  - `8157` → `UNL8157_Init`（`f12_unl8157` / `f12_unl8157_split`）；
  - `70in1` → `BMC70in1_Init`；`70in1B` → `BMC70in1B_Init`；
  - `TF1201` → `UNLTF1201_Init`。

## 三、场景明细与覆盖（19 场景 / 525 步）

### origF11（9 场景 / 215 步）

| 场景 | Init / 关键设置 | 步数 | 覆盖要点 |
|---|---|---:|---|
| `f11_m28` | `Mapper28_Init`（PRG 2 MiB） | 38 | Power/Reset/hooks；`$5000-$5FFF` WriteEXP 寄存器（`V&0x81` 掩码 0x00/0x01/0x80/0x81/0x02/0xFF）；`$8000-$FFFF` 四种 reg 分支；`mode&0x3C` 全部 16 编码（含 `mode&3` 镜像切换）+ 0x41/0x7F 掩码；`outer` 0xFF/0x03；Reset（outer/prg=63/15，mode/chr 保留）；StateRestore 只 Sync 不改 mirror（被固化）；chunks REG/CHR/PRG/MODE/OUTR |
| `f11_m132` | `UNL22211_Init` | 23 | `$4100-$4103` lo 写 + `$4100` 读回（`reg1^reg2\|flag`）；`$8000-$FFFF` hi 写 `cmd` 触发 Sync；`reg[2]` prg/chr 位变化；chunks REGS(4)/CMD |
| `f11_m172` | `Mapper172_Init` | 23 | 同上 + `is172` 的 `(cmd^reg2)` CHR 映射分支（cmd 0x00/0x10/0x20/0x30/0xFF 区分） |
| `f11_m173` | `Mapper173_Init` | 23 | 同上 + `is173` 读回位 `\|0x01` 分支 |
| `f11_unif22211` | `UNL22211_Init`（UNIF 22211） | 23 | 与 iNES 132 同入口的独立场景记录（仅记录） |
| `f11_m216` | `Mapper216_Init` | 15 | `$5000` 写空操作 / 读返回 0；`$8000-$FFFF` 地址位驱动 `prg=A&1`、`chr=(A&0x0E)>>1`（V 忽略）；chunks PREG/CREG |
| `f11_m225` | `Mapper225_Init` | 23 | `$5000-$5FFF` 低 RAM 门控（`A&0x800`）、`extraRAM[A&3]=V&0x0F`、读回/DB；`$8000-$FFFF` bank/mirr/mode/chr/prg 全位段（8000/9000/AFC0/C123/FFFF/803F）；Reset 保持 chr/mirr/extraRAM；chunks PROT(4)/PRG/CHR/MODE/MIRR |
| `f11_m255` | `Mapper255_Init`（委托 225） | 23 | 同 225 独立场景记录 |
| `f11_m228` | `Mapper228_Init` | 24 | `$5000-$5FFF` RAM 写掩码与读回；`$8000-$FFFF` `areg/vreg` 映射含 `page&0x30==0x30 → -0x10` 分支、`(>>6&1)&(>>5&1)`、`prgh` 加减、镜像位、CHR 低 nibble+低 2 位；Reset 清空 mram/areg/vreg；chunks MRAM(4)/AREG(2)/VREG |

### origF12（7 场景 / 160 步，含 `setprg16r`）

| 场景 | Init / 关键设置 | 步数 | 覆盖要点 |
|---|---|---:|---|
| `f12_m31` | `Mapper31_Init` | 19 | Power（`regs[7]=0xFF`、`setchr8(0)`）；`$5000-$5FFF` 8 个 4 KiB PRG 槽写、`A&7` 别名（`$5008/$5FFF`）；`$6000/$4FFF` 窗外写无操作；chunks REGS(8) |
| `f12_m235_64` | `Mapper235_Init`，`head.ROM_size=4`（64 KiB） | 16 | Power/Reset/hooks；`cmdreg=A` 的 bank 计算与 openbus（bank≥2 触发，读回 DB 并清除）；`&0x400`→MI_0、`&0x800`→prg16、bit12；`$8400/$8C00/$9800/$9000`；Reset（无 unrom 位）；chunks CREG(2)/OB/UROM/UDTA |
| `f12_m235_128` | `Mapper235_Init`，`head.ROM_size=8`（128 KiB） | 22 | bank 0..3 有效 + openbus（`$8004/$8100`）；prg16/镜像分支；**Reset 切换 unrom 分支**（`PRGROMSize&0x20000`）：`UROM=01` 的 unrom 分支（`unromData&7` / 固定 7 / MI_V）、Reset 回非 unrom、再 Reset 回 unrom |
| `f12_unl8157` | `UNL8157_Init`（UNIF 8157），PRG 512 KiB | 22 | `cmdreg=A`：base/bank/lbank 各分支（`$8000/$8004/$8002/$8020/$803C/$80B4/$8234/$8100/$81FC`）；`prg_ptr[1]==null` 走 `setprg16`；`cmdreg&0x100 && PRGsize<1MiB` 的 `UNL8157Read` 低 nibble 重定向读回；Reset 计数 `reset++ &0x1F`（含 29 次复位回绕到 0），chunks REST/CREG |
| `f12_unl8157_split` | `UNL8157_Init`，chip0+chip1 各 512 KiB 分裂 ROM | 17 | **`prg_ptr[1]!=null` 的 `setprg16r(base>>3, ...)` 分支**：base=0(c0)/8(c1) 分别映射 chip0/chip1；bank/lbank 7 分支（`$8020/$803C/$80B4/$8234/$8022`）；Reset 与 `base>>3` 复汇；chunks REST/CREG |
| `f12_70in1` | `BMC70in1_Init`（`is_large_banks=0, hw_switch=0xD`） | 32 | Power；`A<0xC000` 的 mirror/chr 分支与 `A>=0xC000` 的 `bank_mode`（0/0x10/0x20/0x30）+ `prg_bank`；`bank_mode==0x10` 的 `BMC70in1Read` 低 nibble→`hw_switch` 重定向读回；Reset（清 bank_mode/large_bank、`hw_switch++ &0xF`，13 次复位）；chunks LB/DPSW/PRG/CHR/BM/MIRR |
| `f12_70in1B` | `BMC70in1B_Init`（`is_large_banks=1, hw_switch=0x6`） | 32 | 同一写序列；`is_large_banks` 分支：`large_bank=(A&3)<<3`、Sync 跳过 `setchr8`、`hw_switch=0x6` 与 Reset 初值差异 |

### origF14（3 场景 / 150 步，HBlank/IRQ）

| 场景 | Init / 关键设置 | 步数 | 覆盖要点 |
|---|---|---:|---|
| `f14_m117` | `Mapper117_Init`（`GameHBIRQHook`） | 44 | Power（`prgreg=~3/~2/~1/~0`）；`$8000-$8003` PRG、`$8004` 无操作；`$A000-$A007` CHR + `$A008/$A00F` 窗外；`$D000` mirror 写不立即 Sync、经 PRG 写 Sync 生效（0/1 往返）；IRQ：`$C001` latch、`$C003` 装载+bit1、`$E000` bit0、HBlank 递减到 0 触发（`IRQa==3` 条件）、`$C002` 清线；`IRQCount==0` 惰性、仅 bit1 惰性、latch=1 再触发；`$C005/$D001/$E001` 无操作；关键 IRQ 步附 `k=`（IRQA/IRQC/IRQL/PREG/CREG/MREG） |
| `f14_m183` | `Mapper183_Init`（`GameHBIRQHook`） | 53 | Power + `$6000-$FFFF` 写：`$6800-$6FFF`→`prg[3]=A&0x3F`；`$8800/$A800/$A000`→`prg[0..2]` 与固定 `~0`；`$9800` mirr 0..3；`$B000+C/D/E` CHR 8 寄存器低/高 nibble 全写（含 4 个地址基座与索引计算）；`$F000/$F004` IRQC 低/高 nibble、`$F008` IRQa（清 IRQPre + IRQEnd）、`$F00C` IRQPre=16；HBlank 自增：`IRQPre=16` 时 count=254 触发（253 次不触发/第 254 次触发）、`IRQPre=0` 时 count=238 触发、`IRQa=0` 惰性、`IRQPre=16+count=0xF0` 边界；关键 IRQ 步附 `k=`（PRG/CHR/MIRR/IRQC/IRQP/IRQA） |
| `f14_unltf1201` | `UNLTF1201_Init`（UNIF TF1201，`GameHBIRQHook`） | 53 | 地址变换 `A=(A&0xF003)\|((A&0xC)>>2)`；`$8000` prg0/`$A000` prg1/`$9000` mirr/`$9001` swap(0..3) 与 `SyncPrg` 两分支（`~1` 位置）；`$B000-$E003` CHR 8 寄存器低/高 nibble 全写（4 基座 × 4 低位组合）+ 别名（`$B004`→`$B001`）+ `$8001` 无操作；`$F000/$F002` IRQC、`$F001/$F003` IRQa=V&2 + **`scanline<240` 时 `IRQCount-=8`**（scanline 0 / 100 / 240 三态分别实测），hblank 自增到 237 触发、238 不再触发、`IRQa=0` 惰性；关键 IRQ 步附 `k=`（PRG0/PRG1/MIRR/SWAP/CHR/IRQC/IRQP/IRQA） |

> 三族合计 525 个 step 记录 + 9 条族级交叉检查 = **534 条断言**（非 capture 实跑 534/534）。每个场景开头固定有 `init`、`power` 两个步（`power` 记录 Power() 之后的初始状态与初始 chunks）。

## 四、golden 文件

| 文件 | 场景数 | steps | 字节数 | 备注 |
|---|---:|---:|---:|---|
| `tests/fixtures/golden_origF11_fingerprint.txt` | 9 | 215 | 35864 | `;MISS` = 0 |
| `tests/fixtures/golden_origF12_fingerprint.txt` | 7 | 160 | 27275 | `;MISS` = 0 |
| `tests/fixtures/golden_origF14_fingerprint.txt` | 3 | 150 | 31324 | `;MISS` = 0 |

- 版式：`#` 注释头（说明字段与 legacy 捕获来源 HEAD `72fb9e7`）+ `steps N` + 每步 `  <scenario>_<label> <snapshot>`。
- capture 只在 legacy 代码上执行；**迁移后不得重捕获**，只能逐字通过。

## 五、共享文件追加项（仅一处）

- `tests/CMakeLists.txt`：在 F48 注册块之后**追加**：
  - `fceux11_add_test_executable(fceux11_mapper_p3b_anchor_test ...)`（依赖列 `mapper_p3b_anchor_test.cpp`、`mapper_p3b_anchor_probe.h`、`git_info_stub.cpp`）
  - `add_test(NAME mapper_p3b_anchor_test ... WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})`
- **未触碰**：`src/boards/*`、`src/rust/*`、`src/mapper_*`、`unif.rs`、`plan.rs`、`build.rs`、执行器 / dispatch / sentinel / handler id / op kind / byte-diff case / 既有测试与金标 / 其它族文件。
- 依赖资源（仅供集成者迁移时参考，**本次不申请、不写入**）：handler id 预留按基线 `origF11 186..199`、`origF12 200..206`、`origF14 207..209`；UNIF sentinel 需求 4 个（`8157`、`70in1`、`70in1B`、`TF1201`），`22211` 复用 132；op 面未见超出既有 op（`setprg4/8/16/32`、`setprg16r`、`setchr1/8`、`setmirror`、InstallWrite/Read、HBlank hook、state cells）。

## 六、实跑变异（3/3，注入→红→还原→绿，无残留）

> 注：三条变异均在 **509-step / 518 断言**的探针修订版上实跑（随后为每场景补了通用 `power` 快照步，最终版为 525-step / 534 断言；改动仅为新增观测，不改变任何变异注入的代码路径；最终版非 capture 实跑 **534/0**）。

| # | 变异 | 类型 | 预期 | 实测（注入） | 实测（还原） |
|---|---|---|---|---|---|
| M1 | `mapper_p3b_anchor_probe.h` 中 `unltf1201` 的 scanline<240 分支 `set_scanline(100)`→`set_scanline(240)` | 探针步骤 | 红 | `Passed: 515 / Failed: 3`（`f14_unltf1201_arm_scan100_e9_sub8` / `hb_scan100_11` / `hb_scan100_12_irq`，EXIT=1） | `Passed: 518 / Failed: 0`，EXIT=0（该修订版基线） |
| M2 | `src/boards/tf-1201.cpp` HBlank 计数阈值 `if (IRQCount == 237)`→`236`（临时） | legacy 行为 | 红 | `Passed: 515 / Failed: 3`（`f14_unltf1201_hb_79` / `hb_scan100_11` / `hb_236`，EXIT=1） | `Passed: 518 / Failed: 0`，EXIT=0（该修订版基线）；`git diff -- src` 为空 |
| M3 | `src/boards/8157.cpp` split 分支 `setprg16r(base >> 3, ...)`→`setprg16r(0, ...)` 两行（临时） | legacy 行为 | 红 | `Passed: 512 / Failed: 6`（6 个 `f12_unl8157_split_*` 步骤失败，EXIT=1） | `Passed: 518 / Failed: 0`，EXIT=0（该修订版基线）；`git diff -- src` 为空 |

> 初版 M1 曾选 `count_0` 附近 scanline 改动，因后续写计数覆盖而无快照差异（假绿）⇒ 已改为直接观测 IRQC/IRQA 的增强步骤并在上表重跑；**发现并修补了观测空洞**。

## 七、门禁读数（worktree 独立构建 + vcpkg PATH）

| 门禁 | 读数 |
|---|---|
| 构建 | `cmake --build build/wt-p3b-build --parallel 3` **EXIT=0**（全量 160 目标） |
| 目标测试非 capture | `fceux11_mapper_p3b_anchor_test.exe`（cwd `tests`）**534 / 0，EXIT=0**（三族 525 step + 9 族级检查） |
| `ctest -LE perf` | **88/88**（100% tests passed，0 failed，EXIT=0；含 `mapper_p3b_anchor_test`） |
| `cargo test -p fceux11-mapper --lib` | **317 passed / 0 failed**（EXIT=0） |
| license header check | `python scripts/license_headers/check.py`：scanned **694** / whitelist **58** / **EXIT=0** |
| EOL | 新增 C++（probe 1279 行 / test 288 行）、`tests/CMakeLists.txt` 与三份 golden 全 CRLF（lf=0）；`git diff -- src` 为空 |

## 八、Caveat

1. **golden 不得重捕获**：三份 fixture 都是 legacy `72fb9e7` 行为冻结；迁移后同一 fixture 必须原样通过，不得改字段、不得用 capture 环境变量重录。
2. **8157 split 仅映射 chip0/chip1**：`setprg16r(base>>3,...)` 的 `base>>3` 可为 0..7，但未映射 chip 的 `prg_ptr` 为 null 时 legacy `setpageptr` 会把 `page[]` 写 0，随后 `CartBR` 会解引用 null。探针只走 `base>>3 ∈ {0,1}`（chip0/chip1 均有效），覆盖 `prg_ptr[1]!=null` 的 `setprg16r` 分支而不触发 null 页。
3. **235 依赖 `head.ROM_size`**：`Mapper235_Init` 用 `head.ROM_size * 16384` 算 `PRGROMSize`；探针在 Init 前显式设 `head.ROM_size=4/8` 并按同尺寸建 PRG 缓冲（64/128 KiB），才覆盖 unrom 切换与非 unrom 两个分支。
4. **legacy 行为固化的两处「怪癖」**：
   - `28.cpp` 的 `StateRestore` 只调用 `Sync()`，不重放 `SyncMirror()` ⇒ 探针 `corrupt` 强设 mirror=0 后 `restored` 仍是 mirror=0（golden 固化此语义，迁移需保留直译语义）；
   - `tf-1201.cpp` `StateRegs` 中 `{"PRG0", &prg0}` 与 `{"PRG1", &prg0}` 都指向 `prg0`（PRG1 chunk 实为 prg0 值）⇒ golden 的 `PRG1:12` 已固化；迁移若按「修复」重写会红，须由业主另立裁决。
5. **M235 read 的 openbus 是读副作用**：`M235Read` 读到 openbus 时清除标志并返回 DB；快照 `r=` 会消费一次 ⇒ 连续两个快照（`openbus` / `after_read`）固化 read-then-clear 顺序，迁移读处理器必须逐字同语义。
6. **HBlank 三种计数模型不同**（已各自覆盖）：117 递减、`IRQa==3` 且计数归零触发；183 递增、`(IRQCount - IRQPre)==238` 触发且 `$F008=0` 清 `IRQPre`；tf1201 递增、`==237` 触发、`$F001/$F003` 置 `IRQa=V&2` 且 `scanline<240` 时 `IRQCount-=8`。
7. **UNIF 场景不是 .unf 装载测试**：按基线要求不造 `.unf`，UNIF 名称仅通过直接 Init 的同进程/族级指纹记录；迁移后由集成者在 `unif.rs` 落 sentinel 时复用本族 golden。
8. **探针的读地址表**均为该板已安装读处理器地址（CartBR 或板级读），不依赖引擎默认读行为；`windows_post` 以 `GetWriteHandler(0)/GetReadHandler(0)` 为参照，不含函数指针绝对值。
9. **构建环境备注**：本 worktree 的未跟踪生成头 `src/rust/fceux11_rust.h` 在收尾阶段缺失（cargo 认为 crate fresh 不会重写它），通过重跑同参数 `cargo build --release --target x86_64-pc-windows-msvc --features direct-adapter,gba`（仅 touch `src/rust/build.rs` 的 mtime，内容未改）重新生成；随后全量重编译 + 重链并复跑 `ctest -LE perf` 88/88。**未改动任何产品源码内容**（`git status` 仅本交付 7 文件）。
