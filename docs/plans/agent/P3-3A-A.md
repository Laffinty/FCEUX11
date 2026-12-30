# P3 第 3 批 · Worker A 锚先行交付文档（稳定键 origH01）

> **状态：锚先行已交付**（detached worktree `build/wt-b3a`，基于 main @ `23c226c`）
> 提交：锚提交见 `git log --oneline -1`（探针头 + 组级测试 + 一份 golden + `tests/CMakeLists.txt` 追加注册 + 本文件）
> 约束：**未迁移任何板、未改产品源码、未分配 handler id / op kind / UNIF 板码、未新增 byte-diff case、未 push、未建分支**
> 验证：构建 EXIT=0 · `ctest -LE perf` **98/98** · 探针非 capture **194/0** · 变异 **11/11** 闭合 · cargo mapper **547/0** / formats **171/0** / f11qa **185/0** · license **EXIT=0**

---

## 一、稳定键 ↔ 族号映射

> 文件名 / golden 键 / 探针表一律用稳定键 `origH01`；当前生成器族号 `F03` 只写在这里，不作文件名。

| 稳定键 | 当前族号 | 板文件（8 个） | iNES 面 | UNIF 面 | 场景数 | 步数 |
|---|---:|---|---|---|---:|---:|
| `origH01` | F03 | `34.cpp` / `82.cpp` / `99.cpp` / `lh32.cpp` / `156.cpp` / `177.cpp` / `246.cpp` / `ks7012.cpp` | 34, 82, 99, 125, 156, 177, 246 | KS7012（另 LH32 与 iNES 125 同一 `LH32_Init`） | **8** | **190** |

- 探针 `tests/f11qa/boards/mapper_b3a_anchor_probe.h`：`ScenarioDef` 表 8 个 `BoardKind`，全部 `family="origH01"`。
- 组级测试 `tests/f11qa/boards/mapper_b3a_anchor_test.cpp`：拉取单份 `kFamilies`（`origH01`）逐 step 比对。
- 校验断言 = **190 步**（label + snapshot 逐字）+ **4 条结构断言**（children_ok / golden 可读非空 / 场景数 8 / 总步数 190）= **194**。
- 本族 IRQ 形态 none（`i=` 恒 0），能力成因 `B-cheat-cell`；无 IRQ/hook 安装。

---

## 二、逐场景步数与覆盖清单

| 场景 | 步数 | legacy 文件 / Init | 覆盖要点 |
|---|---:|---|---|
| `34` | 20 | `src/boards/34.cpp` / `Mapper34_Init` | `$7FFD/$7FFE/$7FFF` → `regs[0..2]`（prg32 / chr4 lo / chr4 hi）；`$8000-$FFFF` 写 `regs[0]`；`$7FFC/$7FFB` 落 CartBW（WRAM）；`$7FFE=0xFF/-1`、`$7FFD=0xFE` 的高位截断；`restore`；savestate 块 `WRAM+REGS` |
| `82` | 28 | `src/boards/82.cpp` / `Mapper82_Init` | `$7EF0-$7EF5` → `regs[0..5]`（`regs>>1` chr2 + chr1）；`$7EF6` ctrl bit0 mirror + bit1 CHR nametable swap（0x0000↔0x1000）；`$7EF6=0xFF` 掩码 `&3`；`$7EFA-$7EFC` → `regs[6..8]=V>>2`（prg8 三窗）；`$7EF7-$7EF9` 无 case 仍 Sync；`$7EEF/$7EFF/$6000` 落 CartBW；`$8000` 默认写；`restore`；块 `WRAM+REGS+CTRL` |
| `99` | 18 | `src/boards/99.cpp` / `Mapper99_Init` | 唯一写处理器在 `$4016`（latch）：`0x04/0x08/0x0C/0xFF/0x02/0x00` 覆盖 `chr8=(latch>>2)&1` 与 `setprg8(0x8000,latch&4)`（VS Gumshoe 特例）+ `setprg32(0x8000,0)`；`$6000/$7FFF` CartBW（WRAM）；`$4017/$8000` 默认写；`restore`；块 `WRAM+LATC` |
| `125` | 20 | `src/boards/lh32.cpp` / `LH32_Init`（iNES 125） | `$6000` 写 `reg` 同时映射 `setprg8(0x6000, reg)`（PRG 进 0x6000 窗）；固定窗 `$8000=~3` / `$A000=~2` / `$E000=~0` / `$C000=setprg8r(0x10)` WRAM；`setchr8(0)`；`$6001/$5FFF/$E000/$8000/$BFFF` 窗外/默认；`$C000/$DFFF` CartBW（WRAM）；`restore`；块 `WRAM+REG` |
| `156` | 39 | `src/boards/156.cpp` / `Mapper156_Init` | `$C000-$C00F` 全 16 个 chrlo/chrhi 寄存器逐一写；`$C010` prg16；`$C014` mirr+mirrisused（3 种 mirr 取值）；`$C011/$C013/$C015/$CFFF` 无 case；`$C010=0xFF` prg16 全 1；`$6000/$7FFF` CartBW、`$BFFF` 默认；`restore`；**Reset（`M156Reset` 只清零变量不 Sync，映射保持旧值直到下一次写触发 Sync）**；写后 Sync；块 `WRAM+PREG+CRGL+CRGH+MIRR` |
| `177` | 18 | `src/boards/177.cpp` / `Mapper177_Init` | `$8000/$FFFF/$8001` 写 `reg`：`setprg32(0x8000, reg&0x1F)` + `setmirror(((reg&0x20)>>5)^1)`（0x00/0x05/0x1F/0x20/0x25/0xFF/0x01/0x03）；`setchr8(0)`；`$6000/$7FFF` CartBW（WRAM）；`restore`；块 `WRAM+REG` |
| `246` | 24 | `src/boards/246.cpp` / `Mapper246_Init`（**原无锚**） | `$6000-$67FF` 写 `regs[A&7]`：逐 0x6000..0x6007 命中 8 个寄存器 + `$6008/$67F8/$67FF` 低位别名；prg8 四窗 + chr2 四窗；`setprg2r(0x10,0x6800,0)` 2 KiB WRAM 切片；`$6800/$6FFF` CartBW 写 WRAM（read_addrs 含 `$6800` 钉读窗）；`$7000/$8000/$FFFF` 默认写；`restore`（**Sync 只重映射 6800-6FFF 与 8000-FFFF ⇒ `$6000/$7000` 两窗保留 corrupt 态**）；块 `WRAM(2048)+REGS` |
| `KS7012` | 23 | `src/boards/ks7012.cpp` / `UNLKS7012_Init`（UNIF-only，**原无锚**） | 直接调用公共 legacy Init（不造 `.unf` 夹具）；`$E0A0`→`reg=0`、`$EE36`→`reg=1`（忽略 V）；`setprg32(0x8000, reg&1)` + `setchr8(0)`；Power `reg=~0` ⇒ 开机 bank1；`$E0A1/$EE37/$8000/$FFFF` 落处理器但无 case；**Reset ⇒ `reg=~0` 且 Sync**（2 次 Reset + 写回）；`$6000/$7FFF` CartBW（WRAM）；`restore`；块 `WRAM+REGS` |

合计 **8 场景 / 190 步**（golden `tests/fixtures/golden_origH01_fingerprint.txt`，208 行）。

---

## 三、锚来源与捕获

- **legacy 来源**：main @ `23c226c` 的未迁移 legacy 板实现（8 个文件，见上表）。
- **捕获命令**（cwd = 本 worktree 的 `tests`）：
  ```powershell
  $env:Path = 'D:\Documents\GitHub\FCEUX11\build\wt-b3a\vcpkg_installed\x64-windows\bin;' + $env:Path
  $env:FCEUX11_MAPPER_B3A_CAPTURE='1'
  ..\..\wt-b3a-build\tests\fceux11_mapper_b3a_anchor_test.exe
  ```
  产物：`tests/fixtures/golden_origH01_fingerprint.txt`（190 步 / 8 场景，**捕获后冻结，迁移阶段不得重捕获**）。
- **非 capture 复跑**：`Passed: 194 Failed: 0`（EXIT=0）。
- **子进程隔离**：父进程用 `std::system` 拉起自身 `--scenario <name> --out <tmp>`；子进程 `fceu11::Initialize()` 后清空 `GameHBIRQHook/GameHBIRQHook2/PPU_hook/GameStateRestore`，再 `ResetCartMapping()` + `SetupCartPRGMapping/SetupCartCHRMapping` → 板 `Init` → Power → 写读序列 → Reset/restore → `FCEUSS_SaveMS`，避免 legacy 文件级 static 跨板污染。
- **夹具填充**：PRG 4 MiB / 2KiB 页字节 `(((i>>11)&0xFF) ^ 0x60)`；CHR 2 MiB / 1KiB 页字节 `(((i>>10)&0xFF) ^ 0xA5)`。
- **快照字段**：`p=`（20 个 CPU 2KiB 页，`<chip>:<2KiB页号>`）、`c=`（8 个 CHR 1KiB 页）、`m=`（4 个 nametable 页 + PPUNTARAM）、`cr=`、`i=`（`IRQlow & FCEU_IQEXT`）、`r=`（默认稳定读地址，246 为 `$6800/$8000/$FFFF`，其余 `$8000/$FFFF`）、`k=`（savestate 块按注册顺序；`<=64` 字节给 `tag:hex`，`>64` 字节（WRAM）给 `tag:len:fnv1a64:head8hex`，仍钉顺序/长度/全内容）。
- **init / power_hooks 步**：`init` 记录 `pw/rs/restore` 标志 + 34 个探针地址的读/写处理器等价类；`power_hooks` 记录 Power 后安装窗口。

### 3.1 特殊 legacy 怪癖（anchored）

1. **`99` 的 `$4016` 转发**：`M99Power` 先保存 `GetWriteHandler(0x4016)` 再安装 `M99Write`，`M99Write` 末尾调用 `old4016(A,V)`。真实引擎在 `PowerNES` 里先 `g_bus.init()` 再 `InitializeInput()` 安装 `B4016`；探针进程没有输入初始化，故探针在 99 场景 `Init` 前安装一个探针本地无操作写处理器 `probe_4016_noop` 作为占位（**曾实测无占位时子进程 99 以 `-1073740791` 崩溃 ⇒ children_ok 断言变红**；这同时是 children_ok 断言的负向实证）。
2. **`156` Reset 不 Sync**：`M156Reset` 清零 `chrlo/chrhi/prg/mirr/mirrisused` 但不调用 `Sync()`，映射保持 Reset 前状态直到下一次 `$C000-$CFFF` 写触发 `Sync`（`reset_no_sync` 与 `after_reset_write_sync` 步捕捉）。
3. **`156` `mirrisused` 不在 savestate**：`StateRegs` 只有 `PREG/CRGL/CRGH/MIRR`；`mirrisused` 是文件级 static 不进 chunks，restore 后 `Sync` 用当前活值。
4. **`246` restore 不完整回滚**：`StateRestore→Sync` 只重映射 `6800-6FFF`（`setprg2r`）与 `8000-FFFF`；`$6000-$67FF` 与 `$7000-$7FFF` 保持探针 corrupt 后的映射（`restore_after` 步捕捉）。
5. **`246` `setprg2r(0x10, 0x6800, 0)`**：2048 字节 WRAM chip 0x10 以 2 KiB 切片映射到 `$6800`，`$6800/$6FFF` 经 `CartBW` 可写（chunk `WRAM:2048` 的 FNV 摘要随写入变化）。
6. **`125` 写 `$6000` 同时改寄存器与 `$6000-$7FFF` PRG 映射**：`Sync()` 先 `setprg8(0x6000, reg)` 再固定 `$8000/$A000/$E000` 与 `$C000` WRAM。
7. **`34` 写窗口边界**：`M34Write` 安装在 `$7FFD-$FFFF`，`$7FFE/$7FFF` 只对精确地址生效，`$8000+$ 一律写 `regs[0]`；`$7FFC` 及以下归 `CartBW`。
8. **`82` 的 `$7EF7-$7EF9` 无 case 但调 `Sync`**，`$7EEF/$7EFF` 落 `CartBW`。
9. **`KS7012` Power 与 Reset 都是 `reg=~0` + `Sync`**：开机即 `setprg32(0x8000, 1)`（bank 1）；`$E0A0/$EE36` 写入值 V 被忽略（固定 0/1）。
10. **WRAM 初值**：全部 WRAM 走 `FCEU_gmalloc`（默认 `RAMInitOption=0` + `default_zero=true` ⇒ 全 0），探针不依赖随机填充；`k=` 摘要已覆盖 WRAM 写入后可观察性。

---

## 四、门禁读数（最终树实测）

| 门禁 | 读数 |
|---|---|
| 全量构建（`cmake --build build/wt-b3a-build --parallel 4`，1407 steps） | **EXIT=0** |
| `ctest -LE perf -j 2 --output-on-failure` | **98 / 98 passed, 0 failed**（含 `#99 mapper_b3a_anchor_test` 5.02s；总耗时 108.51 s；CTEST_EXIT=0） |
| 探针非 capture（`fceux11_mapper_b3a_anchor_test.exe`） | **Passed 194 / Failed 0**（EXIT=0） |
| `cargo test -p fceux11-mapper --lib` | **547 passed; 0 failed; 0 ignored** |
| `cargo test -p fceux11-formats --lib` | **171 passed; 0 failed; 0 ignored** |
| `cargo test -p f11qa --lib` | **185 passed; 0 failed; 0 ignored** |
| `python scripts/license_headers/check.py` | scanned **706** / allowed 58 / **EXIT=0** |
| golden 自检 | 无 `MISS` / `NOSTATE`（计数 0），`scenes 8`，逐场景步数与 `scene` 头一致 |

---

## 五、变异体清单（11/11 实跑闭合，最终无残留）

> 每条变异均注入 → 增量构建目标 → 运行探针（非 capture）确认变红 → 按字节还原 → 重建复跑确认 **194/0** 绿。M1/M2/M11 改探针或 legacy `34.cpp` 的 state 表，M3–M10 改 legacy 板文件；全部还原后 `git diff -- src` 为空。

| # | 注入点 | 红读数（Passed / Failed） | 还原后 |
|---|---|---|---:|
| M1 | 探针（34）`w(0x7FFD, 0x00)` → `0x01` | 191 / 3 | 194 / 0 |
| M2 | 探针 scenario 表移除 `{"246", "origH01", M246, 0}`（场景数 8→7、live 190→166） | 145 / 25（含 scenes 7 / steps 166 两条结构断言） | 194 / 0 |
| M3 | legacy `src/boards/34.cpp` `case 0x7ffe: regs[1]=V` → `regs[0]=V` | 180 / 14 | 194 / 0 |
| M4 | legacy `src/boards/82.cpp` `ctrl = V & 3` → `V & 1` | 178 / 16 | 194 / 0 |
| M5 | legacy `src/boards/99.cpp` `setchr8((latch >> 2) & 1)` → `>> 3` | 192 / 2 | 194 / 0 |
| M6 | legacy `src/boards/lh32.cpp` `setprg8(0x8000, ~3)` → `~2` | 177 / 17 | 194 / 0 |
| M7 | legacy `src/boards/156.cpp` `setmirror(mirr ^ 1)` → `setmirror(mirr)` | 179 / 15 | 194 / 0 |
| M8 | legacy `src/boards/177.cpp` `setprg32(0x8000, reg & 0x1f)` → `& 0x0f` | 190 / 4 | 194 / 0 |
| M9 | legacy `src/boards/246.cpp` `regs[A & 7] = V` → `regs[A & 3] = V` | 179 / 15 | 194 / 0 |
| M10 | legacy `src/boards/ks7012.cpp` `case 0xE0A0: reg = 0` → `reg = 1` | 190 / 4 | 194 / 0 |
| M11 | legacy `src/boards/34.cpp` `{ regs, 3, "REGS" }` → `{ regs, 2, "REGS" }`（k= 块长度/顺序断言） | 191 / 3（3 个 state 步 snapshot mismatch） | 194 / 0 |

> 另：99 无 `$4016` 占位处理器时实测子进程崩溃（`-1073740791`，`FAIL: child origH01/99`），构成 children_ok 断言的负向实证（修复探针占位后复绿）。

---

## 六、留给迁移阶段的资源需求（只列需求，本 worker 不落任何资源）

| 需要 | 值 | 用途 |
|---|---|---|
| 新 op kind | **无**（复用既有 op：SetPrg8/16/32、SetPrg8r(0x10)、**SetPrg2r(0x10) = op 27**、SetChr1/2/4/8、SetChr8、SetMirror） | 族内无新操作语义 |
| 新 handler id（每桥表 × 方向，由集成者按序发放） | **8 个写 handler**（34/82/99/125/156/177/246/KS7012 各 1 个板专有写处理器）；引擎 CartBR/CartBW 用引擎保留 id 0；无专用读处理器 | 板级写处理器；99 的 `$4016` 写 handler 另需转发链能力（见下） |
| 板码 | 7 个 iNES 号（34, 82, 99, 125, 156, 177, 246）+ **UNIF 名 `KS7012` 需一个板码**（可能还有 UNIF 名 `LH32` 复用 125 实现 / 复用既有映射）；sentinel 600..629 已用满 ⇒ 由集成者新申请区间或复用 | UNIF 装载器与 Rust 板表 |
| state cells | 每板寄存器 cell（34: 3B；82: 9B+1B；99: 1B；125: 1B；156: 1B+8B+8B+1B；177: 1B；246: 8B；KS7012: 1B）+ WRAM cell（chip 0x10，8192B；246 为 2048B）；chunk 顺序与 tag 见 §二 | 指纹 `k=` 逐字通过 |
| 特殊能力 | ① `99`：`$4016` 写处理器需转发到已安装的输入写处理器（旧 `old4016` 链）；② `156`/`KS7012`：板级 Reset 处理器（`156` 的 Reset 只清零不 Sync；`KS7012` 的 Reset `reg=~0` + Sync）；③ `246`：state restore 只重映射 6800-6FFF/8000-FFFF（保留其余窗）；④ `246`：`setprg2r(0x10,0x6800,0)` 2 KiB WRAM 切片 | 与冻结指纹逐字一致 |
| byte-diff case | 新增 `src/rust/crates/f11qa/src/runner/mapper_cases/origH01.rs`（族文件，集成者仅在 `all()` 加一行）；34/82/99/125/156/177 的既有 byte-diff 金标可复用；246/ks7012 本锚即冻结指纹 | 迁移门禁 |
| A1 名单 | 移除 **246**（当前在 `kUnregisteredBoardPowerMappers`）；其余 7 板不在名单 | 迁走后不再算未注册板 |
| 新测试 | `tests/f11qa/boards/mapper_b3a_migration_test.cpp`（族迁移门禁）+ Rust 族锁测试 | 迁移门禁 |
| 集成者独占文件 | `boards/mod.rs`、`dispatch.rs`、`fceux11_rust.h`、`tests/CMakeLists.txt`（迁移测试块追加）、`tests.json` | 由集成者落表 |
| 遗留登记 | `246.cpp` 当前**没有 `MapperEntryRegister` 块**（其余 7 个文件都有）：迁移时需按既有模式注册（或确认集成者 dispatch 接线） | 板级注册 |

> handler/cells/plan 生成器口径 3/3/0（族级）；上表为逐板实测展开（8 个板专有写 handler，读全走引擎 CartBR）。

---

## 七、共享文件改动（追加式最小改动）

仅修改 1 个共享文件：
- `tests/CMakeLists.txt`：在唯一末尾 PATH 注入块之前**追加 15 行**，注册 `fceux11_mapper_b3a_anchor_test` 目标（`mapper_b3a_anchor_test.cpp` + `mapper_b3a_anchor_probe.h` 依赖 + `git_info_stub.cpp`）与 ctest `mapper_b3a_anchor_test`（WORKING_DIRECTORY `tests`）。

新增文件（均在 worktree 内）：
1. `tests/f11qa/boards/mapper_b3a_anchor_probe.h`（GPL 头；8 BoardKind / 8 场景）
2. `tests/f11qa/boards/mapper_b3a_anchor_test.cpp`（GPL 头；子进程驱动 + origH01 golden 比对）
3. `tests/fixtures/golden_origH01_fingerprint.txt`（190 步 / 8 场景；冻结）
4. `docs/plans/agent/P3-3A-A.md`（本文件）

未触碰：`src/boards/*`、`src/rust/*`、`src/mapper_*`、`unif.rs`、`plan.rs`、`build.rs`、执行器、dispatch、既有测试/金标、其它族文件（`git diff -- src` 为空）。
