# P3 第 3 批 · Worker C 锚先行交付文档（稳定键 origH06 / origH07 / origH08 / origH09 / origH10）

> **状态：锚先行已交付**（detached worktree `build/wt-b3c`，基于 main @ `23c226c`）
> 提交：本提交（见 `git log --oneline -1`；探针 + 组级测试 + 五份 golden + `tests/CMakeLists.txt` 追加注册 + 本文件）
> 约束：**未迁移任何板、未改产品源码、未分配 handler/op/板码、未新增 byte-diff case、未 push、未建分支**
> 验证（Release 配置，匹配 CI `f11qa.yml`）：全量构建 EXIT=0 · `ctest -LE perf` **98/98**（84.07 s，EXIT=0；含 `#99 mapper_b3c_anchor_test`）· `cargo test -p fceux11-mapper --lib` **547/0** · `-p fceux11-formats --lib` **171/0** · `-p f11qa` **EXIT=0** · license **706/58 EXIT=0** · 探针非 capture **Passed 258 / Failed 0** · 变异 **14/14** 闭合

---

## 一、稳定键 ↔ 当前族号映射

> 稳定键（文件名 / golden 键）使用第 3 批命名空间 `origHxx`；当前生成器族号只写在这里，不作文件名。

| 稳定键 | 当前族号 | 板文件 | iNES / UNIF | 场景数 | 步数 |
|---|---:|---|---|---:|---:|
| `origH06` | F28 | `src/boards/ks7037.cpp` | UNIF-only（KS7037 / LH10） | 2 | **64**（KS7037 32 + LH10 32） |
| `origH07` | F29 | `src/boards/pec-586.cpp` | iNES 257 | 2 | **75**（257 41 + 257_512k 34） |
| `origH08` | F30 | `src/boards/190.cpp` | iNES 190 | 1 | **28** |
| `origH09` | F31 | `src/boards/32.cpp` | iNES 32 | 1 | **37** |
| `origH10` | F32 | `src/boards/186.cpp` | iNES 186 | 1 | **38** |
| **合计** | | **5 个 legacy 板文件 / 7 个 BoardKind** | | **7** | **242** |

- 探针 `tests/f11qa/boards/mapper_b3c_anchor_probe.h`：`ScenarioDef` 表按稳定键分族，7 个 `BoardKind`（KS7037 / LH10 / PEC586 / PEC586_512K / M190 / M32 / M186）。
- 组级锚测试 `tests/f11qa/boards/mapper_b3c_anchor_test.cpp`：拉取 5 个 `kFamilies` golden 文件逐 step 比对（label + snapshot 逐字）。
- 校验断言 = 242 步 + 16 条结构断言（1 条全局 `children_ok` + 每族 3 条：可读非空 / 场景数 / 总步数）= **258**。
- **资源需求（留给迁移阶段，本 worker 不落任何资源，逐项见 §七）**：handler 量级 **25**（3/5/5/6/6）、snapshot cells **18**（4/3/5/3/3）、plan ops 估算 0/0/1/0/1；**无新 op kind**（`OpKind::SetMirrorW = 9` 已存在）；origH06 需 2 个新 UNIF sentinel 板码，其余 iNES 号复用；5 族各需 1 个 byte-diff case 模块（不新增）。

---

## 二、锚来源与捕获（legacy HEAD `23c226c`）

- **legacy 来源**：main @ `23c226c` 的未迁移 legacy 板实现（5 个文件，见 §2.1）。
- **构建配置**：**Release**（`cmake -S ... -B ... -G Ninja -DCMAKE_BUILD_TYPE=Release`，与 CI `f11qa.yml` 一致）。
  - 本机 CMake 4.3.1-msvc1 不带 build type 时默认生成 Debug：Debug 下 ① `crash_once_test` 超时挂起（Release 1.64 s 通过）、② `32.cpp` 的 `PREG:4` 越界字节为 `05ff0200`（Release `05ff0000`）⇒ **golden 以 Release 捕获冻结**。
- **捕获命令**（cwd = `build/wt-b3c/tests`）：
  ```powershell
  $env:Path = 'D:\Documents\GitHub\FCEUX11\build\wt-b3c\vcpkg_installed\x64-windows\bin;D:\Documents\GitHub\FCEUX11\build\wt-b3c\vcpkg_installed\x64-windows\debug\bin;' + $env:Path
  $env:FCEUX11_MAPPER_B3C_CAPTURE='1'
  & 'D:\Documents\GitHub\FCEUX11\build\wt-b3c-build\tests\fceux11_mapper_b3c_anchor_test.exe'
  ```
- **产物（五份族独立 golden，捕获后冻结；迁移阶段不得重捕获）**：
  - `tests/fixtures/golden_origH06_fingerprint.txt`（64 步 / 2 场景）
  - `tests/fixtures/golden_origH07_fingerprint.txt`（75 步 / 2 场景）
  - `tests/fixtures/golden_origH08_fingerprint.txt`（28 步 / 1 场景）
  - `tests/fixtures/golden_origH09_fingerprint.txt`（37 步 / 1 场景）
  - `tests/fixtures/golden_origH10_fingerprint.txt`（38 步 / 1 场景）
- **非 capture 复跑**：`Passed: 258 / Failed: 0`（EXIT=0）；非 capture 路径不写任何 fixture 文件。
- **子进程隔离**：父进程用 `std::system` 拉起自身 `--scenario <name> --out <tmp>`（临时文件前缀 `b3c_probe_tmp_`）；子进程 `fceu11::Initialize()` 后清空 `GameHBIRQHook / GameHBIRQHook2 / PPU_hook / GameStateRestore` 与 `cpu_instance().set_map_irq_hook(nullptr)`，随后 `ResetCartMapping()` + `SetupCartPRGMapping / SetupCartCHRMapping` → 板 `Init` → `Power` → 写读序列 → `GameStateRestore(0)` → `FCEUSS_SaveMS`，避免 legacy 文件级 static 跨板污染（`ks7037.cpp` 的 `reg[8] / cmd / WRAM / WSync` 被 KS7037 与 LH10 共用）。
- **UNIF 名称处理**：KS7037 / LH10 直接调用 legacy Init 符号（`UNLKS7037_Init` / `LH10_Init`），**不造 `.unf` 夹具**。
- **探针夹具 PRG/CHR 填充**：PRG 4 MiB（`257_512k` 场景为 512 KiB）、2KiB 页字节 `(((i>>11)&0xFF) ^ 0x60)`；CHR 2 MiB、1KiB 页字节 `(((i>>10)&0xFF) ^ 0xA5)`。PRG 尺寸对 pec-586 有语义（`Sync()/Power()` 分支于 `PRGsize[0] == 512*1024`）⇒ 专设 `257_512k` 场景。
- **快照字段**：`p=`（20 个 CPU 2KiB 页 `$6000-$FFFF`，`<chip2hex>:<off6hex>`，chip 含 `10` 以便观察五板全部使用的 WRAM chip 0x10 页）、`c=`（8 个 CHR 1KiB 页 `$0000-$1FFF`，同格式）、`m=`（4 个 nametable 页 0/1/x + PPUNTARAM）、`cr=`（CHRram[0..1]）、`i=`（`FCEU_IQEXT`，五板均不驱动 ⇒ 恒 0）、`r=`（默认稳定读地址，无读处理器为 `--`）、`rv=`（显式读步返回值）、`k=`（savestate V2 type-0x10 chunk 按 `AddExState` 注册顺序解析：`tag:len:payload`，payload ≤64B 为 hex，>64B 为 `fnv1a64:head16:tail16`；`NONE` 表示无注册）、`h=`（**pec-586 场景专用**，`PEC586Hack` 全局）。
- **init / power_hooks 步**：`init` 记录 `pw/rs/restore` 标志 + 35 个固定 `hook_addrs` 的读写处理器指针等价类；`power_hooks` 记录 Power 后同一列表。

### 2.1 逐场景步数与覆盖清单

**origH06（F28，64 步）**

| 场景 | 步数 | legacy 文件 / Init | 覆盖要点 |
|---|---:|---|---|
| `KS7037` | 32 | `src/boards/ks7037.cpp` / `UNLKS7037_Init` | UNIF-only；`$8000-$9FFF` cmd/reg 写窗（`A & 0xE001`：`$8000/$8001` 与 `$9000/$9001` 别名，`$9FFF` reg 别名）；`$C000-$FFFF` 同样路由 `UNLKS7037Write` 但永不命中 case（noop）；`$6000-$7FFF` 与 `$A000-$BFFF` 为 `CartBW`（仅 RAM 页落写：`$6000`=WRAM bank 0、`$7000/$7FFF` 不落、`$B000`=WRAM bank 1）；cmd 掩码 `& 7`（写 `0x0F` 仍为 7）；`reg[3]=0x05` 改 mirror（`setmirrorw(reg[2]&1, reg[4]&1, reg[3]&1, reg[5]&1)`）、reg[4]/reg[5] 逐位参与；reg[6]/reg[7] 改 `$8000/$C000` PRG8；显式读 `$6000/$8000/$B000/$C000`；restore（`corrupt` 后 `GameStateRestore(0)`）；chunks `WRAM:8192`（hash+首尾 16B）、`CMD:1`、`REGS:8` |
| `LH10` | 32 | `src/boards/ks7037.cpp` / `LH10_Init` | UNIF-only；写窗 `$8000-$BFFF` 与 `$E000-$FFFF` 为 `UNLKS7037Write`（仅 `$8000-$9FFF` 命中），`$A000` 不满足 `A & 0xE001`（noop）；`$C000-$DFFF` 为 `CartBW` 写 WRAM；**`$6000-$7FFF` 无写处理器**（读 `CartBR`）；reg 0..7 全量写；`SyncLH10`（`setprg8(0x6000,~1)/8000 reg[6]/A000 reg[7]/setprg8r(0x10,0xC000,0)/E000 ~0/setchr8(0)/setmirror(0)`）；`$7000` 窗外；显式读 `$6000/$8000/$A000/$C000`；restore；chunks 同 KS7037 |

**origH07（F29，75 步）**

| 场景 | 步数 | legacy 文件 / Init | 覆盖要点 |
|---|---:|---|---|
| `257` | 41 | `src/boards/pec-586.cpp` / `UNLPEC586Init` | iNES 257，**PRG 4 MiB ⇒ `PRGsize[0] != 512K` 分支**（Power `reg[0]=0x0E`；`Sync` 的 `bs_tbl[reg[0]&0x7f]` 高/低半字节 `setprg16(0x8000/0xC000)` + `setmirror(MI_V)`；`$8000-$FFFF` 读 `CartBR`）；`reg` 索引 `(A & 0x700) >> 8`（`$5000-$5FFF` 每 `$100` 一寄存器，`$5800/$5900/$5FFF` 别名，`$4FFF` 窗外）；reg0 遍历 `05/10/2F/40/6C/7F/80/FF`（`80/FF` 置 `PEC586Hack=1`，见 `h=`）；reg1..reg7 写；reg4 遍历 `00/10/70/80/F0/FF` 并在 `$5000` 读回（`(DB & 0xD8) | br_tbl[reg[4]>>4]`）；`set_db(0x28)` 的 `db28` 步；`$6000` CartBW；restore（`StateRestore→Sync`；`REG:2:0799` 来自 `w5800 0x07`/`w5900 0x99`）；chunks `WRAM:8192`、`REG:2`、`LNT:4` |
| `257_512k` | 34 | `src/boards/pec-586.cpp` / `UNLPEC586Init` | **PRG 512 KiB ⇒ `PRGsize[0]==512K` 分支**：Power `reg[0]=0x00` 且 `$8000-$FFFF` 安装 `UNLPEC586ReadHi`（`(reg0&0x10) \|\| ((reg0&0x40) && A<0xA000)` → `CartBR`，否则读 `prg_ptr()[0]` 固定窗口 `((0x0107 \| ((A>>7)&0x0F8)) << 10) \| (A & 0x3FF)`）；`Sync` 512K：`reg0&0x10 → setprg32(0x8000, reg0&7)`；否则 `reg0&0x40 → setprg8(0x8000, (reg0&0x0F)\:0x20\:((reg0&0x20)>>1))`；`(reg0&0x18)==0x18 → MI_H` 否则 `MI_V`；reg0 遍历 `01/10/17/40/60/80/18/58/2F`；显式读 `$8000/$9FFF/$A000/$FFFF`（覆盖 `ReadHi` 的 `A<0xA000` 边界）；reg4 DB 读 + `db28`；`$6000` CartBW；restore（**`reg0=0x03` 既不满足 `&0x10` 也不满足 `&0x40` ⇒ `$8000-$9FFF` 保留 corrupt 的 `00:000000..00:001800`；512K `Sync` 从不映射 `$C000-$FFFF` ⇒ 保留 corrupt 的 `00:062000..00:065800`**）；chunks 同 257 |

**origH08（F30，28 步）**

| 场景 | 步数 | legacy 文件 / Init | 覆盖要点 |
|---|---:|---|---|
| `190` | 28 | `src/boards/190.cpp` / `Mapper190_Init` | iNES 190；`$8000-$8FFF` `prgr = V & 7`（`$8FFF` 别名，`$8000=0x03`/`$8FFF=0x05`）；`$9000-$9FFF` 无写处理器（`$9000=0x77` 不落）；`$C000-$DFFF` `prgr = 8 \| (V & 7)`（`$C000=0x02`→10、`$DFFF=0xFF`→15）；`$A000-$BFFF` `chrr[A & 3] = V & 63`（`$A000=0x11`、`$A001=0x22`、`$A002=0x33`、`$A003=0x44`、`$A3FF=0xFF`→`3f`、`$B000=0x40`→`00`、`$A800=0x7F`→`3f`、`$ABFF=0x01`）；`$E000-$FFFF` 无写处理器；`$6000/$7FFF` CartBW；显式读 `$6000/$8000/$C000/$FFFF`；restore（`Mapper190_Restore→Sync` **不重设 mirror** ⇒ `restore_after m=00000f` 保留 corrupt 的 `setmirror(2)`）；chunks `PRGR:1`、`CHRR:4`、`WRAM:8192` |

**origH09（F31，37 步）**

| 场景 | 步数 | legacy 文件 / Init | 覆盖要点 |
|---|---:|---|---|
| `32` | 37 | `src/boards/32.cpp` / `Mapper32_Init` | iNES 32；`$8000-$8FFF` `preg[0]`（`$8FFF` 别名）；`$9000-$9FFF` `mirr`：`00/01/02/03/FE/FF`（bit0 `^1` 翻转硬镜像；bit1 触发 `swap = (mirr & 2) << 13` 交换 `$8000/$C000` PRG 窗）+ `$9FFF` 别名；`$A000-$AFFF` `preg[1]`（`$AFFF` 别名）；`$B000-$BFFF` `creg[A & 7]`（`$B000..$B007` + `$B008=0x99`/`$BFFF=0xAA` 别名）；`$C000-$FFFF` 无写；`$7000` CartBW 写 WRAM；显式读 `$6000/$8000/$A000/$C000/$E000/$FFFF`；restore（`StateRestore→Sync` 按 `mirr=0x02` 重设 `setmirror(MI_V)` ⇒ `m=01010f`）；chunks `WRAM:8192`、**`PREG:4:05ff0000`（越界 2 字节）**、`CREG:8:99223344556677aa`、`MIRR:1:02` |

**origH10（F32，38 步）**

| 场景 | 步数 | legacy 文件 / Init | 覆盖要点 |
|---|---:|---|---|
| `186` | 38 | `src/boards/186.cpp` / `Mapper186_Init` | iNES 186；`$4200-$43FF` `M186Write`（窗口内全部满足 `A & 0x4203`）⇒ `regs[A & 3] = V`：`$4200` `80/FF/3F`（WRAM bank `>>6` = 2/3/0）、`$4201` `05/FF`（`setprg16(0x8000, regs[1])`）、`$4202` `33`、`$4203` `07`、`$4204` 别名、`$43FF`/`$43FD` 别名；`$4400-$4FFF` `SWRAM[A-0x4400]`（`$4400=5A`/`$4401=3C`/`$4FFF=A5`，重写 `77`）；`$5FFF` 窗外；`$6000` CartBW 写 WRAM；显式读 `$4200..$4204/$43FF/$4400/$4FFF`（`M186Read`：`4200→00`、`4202→40`、其余 `FF`；`$4400`/`$4FFF` SWRAM）；后段再写 `$4202=12`、`$43FF=03`、`$4400=77`、`$6000=5A`；显式读 `$6000/$8000/$C000/$FFFF`；restore（`M186Restore→Sync` 只设 PRG 三窗，**不重设 CHR 与 mirror** ⇒ `restore_after c=00:020000..`、`m=00000f`）；chunks `WRAM:32768`、`DREG:4:11091203`、`SWRM:3072`（hash+首尾 16B） |

---

## 三、特殊 legacy 怪癖（锚已捕捉，迁移须逐字保持）

1. **`32.cpp` `PREG:4` 越界读（origH09）**：`StateRegs` 的 `{ preg, 4, "PREG" }` 对 `static uint8 preg[2]` 越界读相邻 2 字节静态。Release 捕获冻结值 `PREG:4:05ff0000`（`preg[0]=0x05` 来自 `$8FFF`、`preg[1]=0xFF` 来自 `$AFFF`，后 2 字节为相邻静态）；Debug 配置为 `05ff0200` ⇒ **编译器/配置敏感的冻结字节**（见 §八）。
2. **`186.cpp`（origH10）**：
   - `M186Power` 的 `regs[0] = regs[1] = regs[2] = regs[3];` 是笔误——把 stale `regs[3]` 赋给 `regs[0..2]` 而非清零（全新进程首个 Power 时 `regs[3]=0` 故 `power` 步呈现全 0；`DREG:4:11091203` 是写序列后的状态）。
   - `M186Power` 不调用 `setmirror` ⇒ `power` 步 `m=xxxx00`（nametable 指针未初始化、`PPUNTARAM=00`）。
   - `M186Restore` 只调 `Sync()`（`setprg8r(0x10,0x6000,regs[0]>>6)`、`setprg16(0x8000,regs[1])`、`setprg16(0xC000,0)`），**不重设 CHR 与 mirror**：`corrupt()`（`setchr8(0x10)`、`setmirror(2)`）后 `restore_after` 保留 `c=00:020000..`（8 页）与 `m=00000f`。
   - `$4200/$4202` 为常量读（`00`/`40`），`$4201/$4203/$4204/$43FF` 读 `FF`；`$4400-$4FFF` SWRAM 3072 字节；`$5FFF` 不在任一窗口（读处理器为默认 `CartBR`/写 `CartBW`）；`$6000-$FFFF` 为 `CartBW`。
3. **`190.cpp`（origH08）**：`Mapper190_Power` 末尾 `setmirror(MI_V)` 使 `power` 步 `m=01010f`；`Mapper190_Restore` 只调 `Mapper190_Sync()`（`setprg8r(0x10,0x6000,0)`、`setprg16(0x8000,prgr)`、`setprg16(0xC000,0)`、`setchr2(0x0000/0x0800/0x1000/0x1800, chrr[0..3])`）**不重设 mirror** ⇒ `restore_after m=00000f`（保留 corrupt 的 `setmirror(2)`）；`$9000-$9FFF` 与 `$E000-$FFFF` 无写处理器。
4. **`pec-586.cpp`（origH07）**：
   - 双 `PRGsize[0] == 512*1024` 分支（见 §2.1 两场景）；非 512K 分支 Power `reg[0]=0x0E` + `$8000-$FFFF` 读 `CartBR`；512K 分支 Power `reg[0]=0x00` + 安装 `UNLPEC586ReadHi`。
   - 512K 分支的 `Sync()` **从不映射 `$C000-$FFFF`**，且 `reg[0]` 不满足 `&0x10`/`&0x40` 时不改 `$8000-$9FFF` ⇒ restore（`reg0=0x03`）后 `$8000-$BFFF` 保留 corrupt 的 `00:000000..00:003800`、`$C000-$FFFF` 保留 corrupt 的 `00:062000..00:065800`。
   - `StateRegs` 的 `LNT`（`uint32 lastnt`，从未写入）是 **3 字节 tag**：`AddExState` 分配 `strlen+1` 字节但 `SubWrite` 总写 4 字节 ⇒ 第 4 字节是堆垃圾；探针按「前缀 + NUL」匹配并记录 `LNT:4:00000000`。
   - `$5000-$5FFF` 读处理器返回 `(DB & 0xD8) | br_tbl[reg[4] >> 4]`（与 `DB` 相关 ⇒ 探针 `set_db(0x28)` 并记录 `db28` 步）；写处理器置全局 `PEC586Hack = (reg[0] & 0x80) >> 7`（快照 `h=`）；`$4FFF` 窗外；`$6000-$7FFF` `CartBW`。
5. **`ks7037.cpp`（origH06）**：同一文件提供 `UNLKS7037_Init` 与 `LH10_Init`，共用文件级 static `reg[8]/cmd/WRAM/WSync`（靠子进程隔离）；`UNLKS7037Write` 的 `A & 0xE001` 只命中 `$8000/$8001`、`$9000/$9001`；KS7037 的 `$C000-$FFFF` 也路由到同一写函数但永不命中 case（noop）、`$A000/$B000` 与 `$6000/$7000/$7FFF` 为 `CartBW`（仅映射为 RAM 的页落写：`$6000`=WRAM bank 0、`$B000`=WRAM bank 1）；LH10 的 `$6000-$7FFF` **无写处理器**、`$C000-$DFFF` 为 `CartBW` 写 WRAM；`SyncKS7037` 运行期 `setmirrorw(reg[2]&1, reg[4]&1, reg[3]&1, reg[5]&1)` 与 `setmirror(0)`（LH10）。
6. **五板 WRAM chip**：全部使用 `SetupCartPRGMapping(0x10, ...)`（KS7037/LH10/pec/190/32 为 8192，186 为 32768）+ `FCEU_CheatAddRAM`；因此 `p=` 采用 `<chip2hex>:<off6hex>`，`10:xxxxxx` 即 WRAM 页。
7. **restore 观测语义**：`restore` 步先 `corrupt()`（`setprg32(0x8000,0x20)`、`setprg8(0x6000/0xC000/0xE000, 0x30/0x31/0x32)`、`setchr8(0x10)`、`setmirror(2)`）再 `GameStateRestore(0)`；`state_writes`/`state_after` 的 `k=` 直接取自 `FCEUSS_SaveMS(..., 0)` 的 V2 type-0x10 chunk（未压缩）。

---

## 四、变异体验证（14/14 实跑闭合，最终无残留）

> 每条变异：注入 → Release 增量构建 → 非 capture 运行判红（EXIT=1）→ 按字节还原 → 重建复跑确认 **258/0** 绿（EXIT=0）。M1–M8 改探针（每场景 1 条 + chunk 捕获失效 1 条），M9–M13 改 legacy 板文件，M14 篡改金标；全部还原后 SHA256 与本文件 §五 基线逐字一致，`git status` 确认 `src/` 零 diff。

| # | 注入点（文件） | 变异 | 实跑红读数（Passed / Failed） | 失败步示例 | 还原后 |
|---|---|---|---:|---|---|
| M1 | 探针 `KS7037` | `w(0x8001, 0x05)` → `0x07` | 256 / 2 | `KS7037_state_writes`、`KS7037_state_after` | 258/0 |
| M2 | 探针 `LH10` | `w(0x8001, 0x21)` → `0x20` | 247 / 11 | `LH10_w8001_reg6_21_prg8` 起 11 步 | 258/0 |
| M3 | 探针 `257` | `w(0x5400, 0x10)` → `0x00` | 256 / 2 | `257_w5400_reg4_10` 等 2 步 | 258/0 |
| M4 | 探针 `257_512k` | `w(0x5000, 0x40)` → `0x00` | 253 / 5 | `257_512k_w5000_reg0_40_prg8_20` 等 5 步 | 258/0 |
| M5 | 探针 `190` | `w(0x8000, 0x03)` → `0x01` | 257 / 1 | `190_w8000_prgr3` | 258/0 |
| M6 | 探针 `32` | `w(0xB000, 0x11)` → `0x00` | 250 / 8 | `32_wb000_creg0_11` 起 8 步 | 258/0 |
| M7 | 探针 `186` | `w(0x4201, 0x05)` → `0x00` | 257 / 1 | `186_w4201_regs1_05_prg16` | 258/0 |
| M8 | 探针 `snapshot()` | `if (with_chunks)` → `if (false && with_chunks)` | 237 / 21 | `KS7037_state_power` 起 21 个 state 步 | 258/0 |
| M9 | legacy `src/boards/ks7037.cpp:49` | `setmirrorw(reg[2] & 1, ...)` → `setmirrorw((reg[2] & 1) ^ 1, ...)` | 229 / 29 | `KS7037_power`、`LH10_*` 等 29 步 | 258/0 |
| M10 | legacy `src/boards/pec-586.cpp:77` | `PEC586Hack = (reg[0] & 0x80) >> 7` → `PEC586Hack = (reg[1] & 0x80) >> 7` | 233 / 25 | `257_w5000_reg0_80_hack1`、`257_w5000_reg0_ff_hack1` 等 25 步 | 258/0 |
| M11 | legacy `src/boards/190.cpp:45` | `chrr[bank] = V&63` → `chrr[bank] = V&31` | 241 / 17 | `190_wa001_chrr1_22` 起 17 步 | 258/0 |
| M12 | legacy `src/boards/32.cpp:40` | `uint16 swap = ((mirr & 2) << 13)` → `<< 12` | 230 / 28 | `32_w9000_mirr_02_swap` 起 28 步 | 258/0 |
| M13 | legacy `src/boards/186.cpp:66` | `setprg8r(0x10, 0x6000, regs[0] >> 6)` → `(regs[0] >> 6) ^ 1` | 223 / 35 | `186_power`、`186_w4200_regs0_80_wrambank2` 等 35 步 | 258/0 |
| M14 | `tests/fixtures/golden_origH08_fingerprint.txt:13` | `power` 步 `m=01010f` → `m=01010e`（金标篡改） | 257 / 1 | `190_power` | 258/0 |

> 还原证据（SHA256 前 16 位，与注入前基线一致）：probe `723C8E481D308AA6`、test `5F9A54D95C0BAE84`、ks7037 `46FC8F60F9E6B8F1`、pec-586 `0485FB17B1667800`、190 `5F0BF7CE478D59BF`、32 `171CE8E7ADAC6B89`、186 `B8AFBD6B8872F55A`、golden H06 `FEDED19F4BCD12E7` / H07 `3584601AF8277769` / H08 `D85A8136491E1410` / H09 `0F1D91777C80A0BB` / H10 `FE3B0ED717480F25`。

---

## 五、门禁读数（最终树实测，Release 配置）

| 门禁 | 读数 |
|---|---|
| 全量构建（Release / Ninja） | **EXIT=0** |
| `ctest -LE perf -j 2 --output-on-failure` | **98 / 98 passed, 0 failed**（Total Test time (real) = 84.07 s，CTEST_EXIT=0；含 `#99 mapper_b3c_anchor_test`） |
| `ctest -R ^mapper_b3c_anchor_test$ --output-on-failure` | **1/1 Passed**（0.56 s，EXIT=0） |
| `cargo test -p fceux11-mapper --lib` | **547 passed; 0 failed; 0 ignored**（1.35 s，EXIT=0） |
| `cargo test -p fceux11-formats --lib` | **171 passed; 0 failed; 0 ignored**（0.03 s，EXIT=0） |
| `cargo test -p f11qa`（含 doc-tests） | **4 passed; 0 failed**（lib）+ doc-tests 0，EXIT=0 |
| `python scripts/license_headers/check.py` | scanned **706** / whitelist **58** / OK / EXIT=0 |
| 探针非 capture（`fceux11_mapper_b3c_anchor_test.exe`） | **Passed 258 / Failed 0**（`RESULT: PASSED`，EXIT=0） |
| golden 自检 | 五份文件无 `MISS` / `NOCHUNK`；步数与 `scene` 头一致：`scene KS7037 32` / `LH10 32` / `257 41` / `257_512k 34` / `190 28` / `32 37` / `186 38` |

---

## 六、共享文件改动（追加式最小改动）

仅修改 1 个共享文件：
- `tests/CMakeLists.txt`：**追加 16 行**（`git diff --stat`：`tests/CMakeLists.txt | 16 +`），注册 `fceux11_mapper_b3c_anchor_test` 目标（`f11qa/boards/mapper_b3c_anchor_test.cpp` + 探针头 `f11qa/boards/mapper_b3c_anchor_probe.h` 依赖 + `git_info_stub.cpp`）与 `add_test(NAME mapper_b3c_anchor_test ... WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})`（ctest `#99`）。追加位置在 `# v2.0.8 r9 -- apply the vcpkg runtime PATH` 块之前（`tests/CMakeLists.txt:1660` 附近），确保新测试继承 vcpkg DLL 的 PATH 注入；只追加、不改他人块。

新增文件（均在 worktree 内）：
1. `tests/f11qa/boards/mapper_b3c_anchor_probe.h`（GPL 头；7 BoardKind / 7 场景 / 35 hook 地址表）
2. `tests/f11qa/boards/mapper_b3c_anchor_test.cpp`（GPL 头；子进程驱动 + 五族 golden 比对 + 捕获模式）
3. `tests/fixtures/golden_origH06_fingerprint.txt`（64 步 / 2 场景）
4. `tests/fixtures/golden_origH07_fingerprint.txt`（75 步 / 2 场景）
5. `tests/fixtures/golden_origH08_fingerprint.txt`（28 步 / 1 场景）
6. `tests/fixtures/golden_origH09_fingerprint.txt`（37 步 / 1 场景）
7. `tests/fixtures/golden_origH10_fingerprint.txt`（38 步 / 1 场景）
8. `docs/plans/agent/P3-3A-C.md`（本文件）

未触碰：`src/boards/*`、`src/rust/*`、`src/mapper_*`、`unif.rs`、`plan.rs`、`build.rs`、执行器、dispatch、既有测试/金标、其它族文件、`mapper_cases/`、`tests.json`、A1 名单。

---

## 七、留给迁移阶段的资源需求（只列需求，本 worker 不落任何资源）

| 需求 | 内容 |
|---|---|
| handler id | **25 个**：origH06 3 / origH07 5 / origH08 5 / origH09 6 / origH10 6（r8 起按「每桥表 × 方向」唯一性分配，单表容量 253）；由集成者统一发放 |
| snapshot cells | **18 个**（派活表量级 4 / 3 / 5 / 3 / 3，含框架固定 2；上限 24） |
| plan ops | 0 / 0 / 1 / 0 / 1（上限 32；**无新 op kind 需求**——`SetMirrorW = 9`、`SetPrg8/16/32`、`SetPrg8r`、`SetChr2/8`、`SetMirror` 等均已实装） |
| 板码（board code） | origH07 / origH08 / origH09 / origH10 沿用已有 iNES 号（257 / 190 / 32 / 186）；**origH06 为 UNIF-only，KS7037 与 LH10 需 2 个新 UNIF sentinel 板码**（协议 §二：300..335 与 600..629 已用满 ⇒ 集成者须重新申请区间，并落 `unif.rs` 映射） |
| byte-diff case | 5 族各 1 个 `mapper_cases/<族>.rs`（`origH06..origH10`）；本锚未新增、未动 `mapper_cases/` / `tests.json` / A1 名单 |
| 新测试 | 组级锚门禁 `mapper_b3c_anchor_test`（ctest `#99`）已注册；迁移完成后须保持冻结 golden 逐字通过，不得重捕获 |
| 状态/快照语义需求 | ① 32 的 `PREG` 4 字节语义（真实 `preg[0..1]` + 后 2 字节须与冻结值 `05ff0000` 逐字一致）；② 186 的 WRAM 32768、SWRAM 3072（`SWRM`）、`regs[0]=regs[1]=regs[2]=regs[3]` 笔误语义、Restore 只 Sync（不设 CHR/mirror）；③ 190 的 `PRGR`/`CHRR`、Restore 只 Sync 不设 mirror；④ pec-586 的 `PEC586Hack` 全局（`h=` 观测面）+ `PRGsize` 双分支（512K 需读 handler `UNLPEC586ReadHi`）+ `LNT` 3 字节 tag + `$5000` DB 相关读；⑤ ks7037 的 KS7037/LH10 双 profile（共用 `reg[8]/cmd/WRAM` 语义）+ 运行期 `setmirrorw`；⑥ 五板 WRAM 均走 chip `0x10` 的 PRG 映射（`p=` 中 `10:xxxxxx` 位置须一致） |
| AddExState tag/顺序 | ks7037 `WRAM(8192),CMD(1),REGS(8)`；190 `PRGR(1),CHRR(4),WRAM(8192)`；32 `WRAM(8192),PREG(4),CREG(8),MIRR(1)`；186 `WRAM(32768),DREG(4),SWRM(3072)`；pec `WRAM(8192),REG(2),LNT(4)` —— 迁移后 savestate 的 tag、长度、顺序与字节须与 `k=` 逐字一致 |

---

## 八、Caveat / 遗留风险

1. **`32.cpp` `PREG:4` 越界字节的配置敏感性**：golden 以 Release 捕获冻结（`PREG:4:05ff0000`）；Debug 配置下为 `05ff0200`。本地用 Debug 构建跑本测试会在 `32_state_writes` / `32_state_after` 2 步失败（已实测）；CI（`f11qa.yml`）用 Release ⇒ 通过。**本地复跑本测试须 `-DCMAKE_BUILD_TYPE=Release`**。
2. **`crash_once_test` 的 Debug 超时**：本机 CMake 4.3.1-msvc1 未指定 build type 时默认生成 Debug，该配置下 `crash_once_test` 超过 180 s 超时（与本改动无关，未改任何产品源码）；Release 下 1.64 s 通过，Release 全量 ctest 98/98 通过。
3. **legacy 文件级 static**：`ks7037.cpp` 的 `reg[8]/cmd/WRAM/WSync` 被 KS7037 与 LH10 共用；靠每场景独立子进程隔离。跨进程重复装载的 legacy 残留差异不在本锚范围（与 P3-2A 同类）。
4. **186 Power 链式赋值笔误的可观测性**：全新进程首个 Power 时 stale `regs[3]` 为 0，笔误与「清零」在 `power` 步观测值上相同；锚以「Power 后行为 + state chunks + restore 不重设 CHR/mirror」钉住其可观测面。迁移实现若走不同初始化路径须复现本锚观测到的全部行为。
5. **`LNT` 3 字节 tag 第 4 字节**：为堆垃圾（不可复现），探针只按「前缀 + NUL」匹配；迁移后的 savestate tag 第 4 字节差异不影响本锚，但其它 savestate 读取方由迁移阶段另行核对。
6. **`k=` 的长 chunk 摘要**：>64 字节的 WRAM/SWRM chunk 只记录 `fnv1a64:head16:tail16`（非全量字节）；全量逐字节比对若要更严由迁移阶段的 byte-diff case 承担。
7. **`h=` 与 `db28`**：`h=` 仅 pec-586 场景追加；`db28` 步依赖探针调用 `cpu_instance().set_db(0x28)`，迁移实现只看 `$5000` 读结果即可复现（读处理器公式不变）。
