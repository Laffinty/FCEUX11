# P3 第 2 批 · Worker A 锚先行交付文档（稳定键 origF02 / origF06 / origF07）

> **状态：锚先行已交付**（detached worktree `build/wt-p3a`，基于 main @ `72fb9e7`）
> 提交：锚提交见 `git log --oneline -1`（探针 + 组级测试 + 三份 golden + tests/CMakeLists.txt 追加注册 + 本文件）
> 约束：**未迁移任何板、未改产品源码、未分配 handler/op/板码、未新增 byte-diff case、未 push、未建分支**
> 验证：构建 EXIT=0 · `ctest -LE perf` **88/88** · `cargo test -p fceux11-mapper --lib` **317/0** · license **EXIT=0** · 探针非 capture **606/0** · 变异 **6/6** 闭合

---

## 一、稳定键 ↔ 当前族号映射

> 稳定键（文件名 / golden 键）使用协议原族号 `origFxx`；当前生成器族号只写在这里，不作文件名。

| 稳定键 | 当前族号 | 板（iNES 号 / UNIF 名称） | 场景数 | 步数 |
|---|---:|---|---:|---:|
| `origF02` | F01 | 151 / 166 / 167 / 206 / 226 / 233 / 230 / 244 / 354 / 42in1ResetSwitch / 12in1 | 12 | **340** |
| `origF06` | F06 | 175 / 193 / 221 (N625092) / 232 / 234 / AC08 / 64in1NoRepeat / KS7010 | 9 | **236** |
| `origF07` | F07 | KS7013B | 1 | **20** |
| **合计** | | **17 个 legacy 板文件 / 19 个 BoardKind** | **22** | **596** |

- 探针 `tests/f11qa/boards/mapper_p3a_anchor_probe.h`：`ScenarioDef` 表按稳定键分族，19 个 `BoardKind`。
- 组级测试 `tests/f11qa/boards/mapper_p3a_anchor_test.cpp`：拉取三个 `kFamilies` 文件逐 step 比对。
- 校验断言 = 596 步（label + snapshot 逐字）+ 9 条结构断言（可读非空 / 场景数 / 总步数）+ 1 条 children_ok = **606**。
- **资源需求（留给迁移阶段，本 worker 不落任何资源）**：handler id 按基线 §3.1 预留 `147..154`（F02→F01）、`169..183`（F06→F06）、`184..185`（F07→F07）；无新 op；无新 sentinel 板码；无新 byte-diff case。

---

## 二、锚来源与捕获（legacy HEAD `72fb9e7`）

- **legacy 来源**：main @ `72fb9e7` 的未迁移 legacy 板实现（17 个文件，见下表）。
- **捕获命令**（cwd = `tests`）：
  ```powershell
  $env:Path = 'D:\Documents\GitHub\FCEUX11\vcpkg_installed\x64-windows\bin;' + $env:Path
  $env:FCEUX11_MAPPER_P3A_CAPTURE='1'
  ..\..\build\wt-p3a-build\tests\fceux11_mapper_p3a_anchor_test.exe
  ```
- **产物（三份族独立 golden，捕获后冻结）**：
  - `tests/fixtures/golden_origF02_fingerprint.txt`（340 步 / 12 场景）
  - `tests/fixtures/golden_origF06_fingerprint.txt`（236 步 / 9 场景）
  - `tests/fixtures/golden_origF07_fingerprint.txt`（20 步 / 1 场景）
- **非 capture 复跑**：`Passed: 606 Failed: 0`（EXIT=0）。
- **子进程隔离**：父进程通过 `std::system` 拉起自身 `--scenario <name> --out <tmp>`；子进程 `fceu11::Initialize()` 后清空 `GameHBIRQHook/GameHBIRQHook2/PPU_hook/GameStateRestore`，随后 `ResetCartMapping()` + `SetupCartPRGMapping/SetupCartCHRMapping` → 板 `Init` → Power/Reset → 写读序列 → `GameStateRestore(0)` → `FCEUSS_SaveMS`，避免 legacy 文件级 static 跨板污染。
- **UNIF 名称处理**：`42in1ResetSwitch`（板码复用 226）、`221`/`N625092`（板码复用 221）、`AC08`/`64in1NoRepeat`/`KS7010` 直接调用对应 legacy Init 符号，**不造 `.unf` 夹具**。
- **探针夹具 PRG/CHR 填充**：PRG 大小为 4 MiB、2KiB 页字节 `(((i>>11)&0xFF) ^ 0x60)`（AC08 的 prg1 为 `^ 0x55`）；CHR 为 2 MiB、1KiB 页字节 `(((i>>10)&0xFF) ^ 0xA5)`。页填充值用于让基于数据位的读锁存逻辑（尤其 234）可被驱动。
- **快照字段**：`p=`（20 个 CPU 2KiB 页，`<chip>:<2KiB页号>`）、`c=`（8 个 CHR 1KiB 页）、`m=`（4 个 nametable 页 0/1/x + PPUNTARAM）、`cr=`（CHRram[0..1]）、`i=`（IRQ 线）、`r=`（默认稳定读地址，无读处理器为 `--`）、`rv=`（显式读步返回值）、`k=`（savestate chunks `tag:hex`，按注册顺序，含 ORDER/LEN/BYTES）。
- **init / power_hooks 步**：`init` 记录 `pw/rs/restore` 标志 + 34 个探针地址的读/写处理器指针等价类；`power_hooks` 记录 Power 后安装窗口（修复了早期只记 Init 后再全 `-` 的缺口）。

### 2.1 逐场景步数与覆盖清单

**origF02（F01，340 步）**

| 场景 | 步数 | legacy 文件 / Init | 覆盖要点 |
|---|---:|---|---|
| 151 | 20 | `src/boards/151.cpp` / `Mapper151_Init` | 8 个写窗口 `regs[0..7]` 逐一写；`$8FFF/$FFFF` 别名；`$7FFF` 窗外；reg 全 `0xFF`；restore；chunks |
| 166 | 20 | `src/boards/subor.cpp` / `Mapper166_Init` | `r0/r2/r3` 写；`$A000` 分支 `0x08/0x04/0x00/0x14`（含 base toggle）；别名；窗外；restore |
| 167 | 20 | `src/boards/subor.cpp` / `Mapper167_Init` | 与 166 同序列，独立子进程隔离 static |
| 206 | 24 | `src/boards/206.cpp` / `Mapper206_Init` | cmd 0..7 全量 + 掩码 `0x0F/0xFF`；`$8003/$9FFF/$9FFE` 别名；`$7FFF` 窗外；restore |
| 226 | 20 | `src/boards/bmc42in1r.cpp` / `Mapper226_Init` | `$8000/$8001` 写；`0x1F/0x6F/0x8F/0xAF/0xCF` 模式分支（prg16/prg32/mirror）；窗外；restore |
| 233 | 26 | `src/boards/bmc42in1r.cpp` / `Mapper233_Init` | 同写窗口；5 次 Reset（register toggle 状态机 / prg16 分支）+ `state_reset_state` + restore |
| 230 | 21 | `src/boards/230.cpp` / `Mapper230_Init` | `0x27/0x45/0x3F/0xFF/0x1F` 分支、`$FFFF`、Reset×3、state_after_reset、restore |
| 244 | 93 | `src/boards/244.cpp` / `Mapper244_Init` | 4×4 PRG 寄存器遍历 + 8×8 CHR 寄存器遍历、高位忽略、`$9FFF/$FFFF` 别名、窗外、restore |
| 354s0 | 27 | `src/boards/354.cpp` / `Mapper354_Init` | submapper 0（`$F000` 窗口）：case0..7 全写、CHR latch/CR 参数、`$EFFF` 窗外、`$6000` 不写；restore、Reset、写后 |
| 354s1 | 27 | `src/boards/354.cpp` / `Mapper354_Init` | submapper 1（`$E000` 窗口、`$D000` 窗外），其余同 |
| 42in1ResetSwitch | 20 | `src/boards/bmc42in1r.cpp` / `Mapper226_Init` | UNIF 名称场景（直接 Init 226）：完整 226 写序列 |
| 12in1 | 22 | `src/boards/12in1.cpp` / `BMC12IN1_Init` | `$A000/$C000/$E000` 三窗口、`$E000` 模式分支、掩码、`$B000/$D000/$FFFF` 别名、窗外、restore |

**origF06（F06，236 步）**

| 场景 | 步数 | legacy 文件 / Init | 覆盖要点 |
|---|---:|---|---|
| 175 | 23 | `src/boards/175.cpp` / `Mapper175_Init` | `$8000` mirror、`$A000` reg、`$FFFC` 读 resync（`$FFFB` 不清）、`0xFF` 掩码、非窗口地址、`delay=1` 时 restore 只部分恢复（delay 不在 chunks） |
| 193 | 21 | `src/boards/193.cpp` / `Mapper193_Init` | `$6000-$6003` 四寄存器、掩码、`$6004/$5FFF` 窗外、`$8000/$FFFF` CartBW、Reset noop、restore |
| 221 | 31 | `src/boards/n625092.cpp` / `UNLN625092_Init` | 2 字节 cmd + bank 窗口、`$8102/$83FE` 高位、`$BFFF`、`$80F8` 的 `ass` 静态 0→1→2（Reset 后延续）、restore |
| 232 | 20 | `src/boards/232.cpp` / `Mapper232_Init` | `$8000` bank 写（bit3/4 分支）、`$C000` preg、`$BFFF/$7FFF` 窗外、restore |
| 234 | 27 | `src/boards/234.cpp` / `Mapper234_Init` | 读驱动（**无写处理器**）：`$FF80-$FF9F` bank latch（仅 bank==0 时）、`$FFE8-$FFF7` preg、边界 `$FF7F/$FFA0/$FFE7/$FFF8`、restore、Reset×2 |
| N625092 | 31 | `src/boards/n625092.cpp` / `UNLN625092_Init` | UNIF 名称场景（直接 Init 221），同 221 独立子进程 |
| AC08 | 20 | `src/boards/ac-08.cpp` / `AC08_Init` | chip1 映射、`$8000-$8003` 写、`$4025` mirror、`$4024/$4026/$7FFF` 窗外、restore |
| 64in1NoRepeat | 35 | `src/boards/bmc64in1nr.cpp` / `BMC64in1nr_Init` | `$5000-$5003` 窗口、`$8000/$FFFF` 高位写、PRG16/PRG32/mirror/CHR 分支、`$4FFF/$5004/$7FFF` 窗外、restore |
| KS7010 | 28 | `src/boards/ks7010.cpp` / `UNLKS7010_Init` | `$4025` mirror、`$4024/$4026/$4020/$401F/$6000/$8000/$FFFF`、Reset 递增 preg 进位（reset16 preg1 / reset256 preg2）、restore |

**origF07（F07，20 步）**

| 场景 | 步数 | legacy 文件 / Init | 覆盖要点 |
|---|---:|---|---|
| KS7013B | 20 | `src/boards/ks7013.cpp` / `UNLKS7013B_Init` | `$6000-$7FFF` reg、`$8000-$FFFF` mirror 写、`$5FFF` 窗外、`$FFFF`、Reset×2（mirror 保留）、restore、chunks |

---

## 三、变异体验证（6/6 实跑闭合，最终无残留）

> 每条变异均注入 → 构建（增量）→ 运行探针（非 capture）确认变红 → 还原 → 重建复跑确认 **606/0** 绿。M1/M3/M5 改探针，M2/M4/M6 改 legacy 板文件（改成后还原，产品源码最终零 diff）。

| # | 注入点 | 实跑红读数 | 还原后 |
|---|---|---|---|
| M1 | 探针（origF02 151）`w(0xE000, 0x11)` → `0x12` | Passed 597 / Failed 9 | 606/0 |
| M2 | legacy `src/boards/151.cpp` `regs[2]` → `regs[1]` | Passed 592 / Failed 14 | 606/0 |
| M3 | 探针（origF06 175）`w(0xA000, 0x05)` → `0x06` | Passed 601 / Failed 5 | 606/0 |
| M4 | legacy `src/boards/175.cpp` `(reg<<1)+1` → `(reg<<1)+0` | Passed 586 / Failed 20 | 606/0 |
| M5 | 探针（origF07 KS7013B）`w(0x6000, 0x05)` → `0x06` | Passed 605 / Failed 1 | 606/0 |
| M6 | legacy `src/boards/ks7013.cpp` `mirr=(V&1)^1` → `mirr=(V&1)` | Passed 593 / Failed 13 | 606/0 |

> 备注：M4 首轮构建超时曾残留 `175.cpp` 变异并污染同批 M5/M6 读数；已还原并按顺序单独重跑 M4/M5/M6，上表为干净读数。`git status` 确认产品源码零 diff。

---

## 四、门禁读数（最终树实测）

| 门禁 | 读数 |
|---|---|
| 全量构建（`cmake --build build/wt-p3a-build --parallel 3`） | **EXIT=0** |
| `ctest -LE perf -j 2 --output-on-failure` | **88 / 88 passed, 0 failed**（基线 87 + `mapper_p3a_anchor_test`；Test #41；Total ≈123.6 s；CTEST_EXIT=0） |
| `cargo test -p fceux11-mapper --lib` | **317 passed; 0 failed; 0 ignored**（基线 317/0） |
| `python scripts/license_headers/check.py` | scanned **694** / whitelist **58** / **EXIT=0** |
| 探针非 capture（`fceux11_mapper_p3a_anchor_test.exe`） | **Passed 606 / Failed 0**（EXIT=0） |
| golden 自检 | 三份文件无 `MISS` / `NOSTATE`（计数 0），步数与 `scene` 头一致（340 / 236 / 20） |

---

## 五、共享文件改动（追加式最小改动）

仅修改 1 个共享文件：
- `tests/CMakeLists.txt`：在 `mapper_f48_test` 块之后**追加 15 行**，注册 `fceux11_mapper_p3a_anchor_test` 目标（源文件 + 探针头依赖 + `git_info_stub.cpp`）与 ctest `mapper_p3a_anchor_test`（WORKING_DIRECTORY `tests`）。

新增文件（均在 worktree 内）：
1. `tests/f11qa/boards/mapper_p3a_anchor_probe.h`（GPL 头；19 BoardKind / 22 场景）
2. `tests/f11qa/boards/mapper_p3a_anchor_test.cpp`（GPL 头；子进程驱动 + 三族 golden 比对）
3. `tests/fixtures/golden_origF02_fingerprint.txt`（340 步）
4. `tests/fixtures/golden_origF06_fingerprint.txt`（236 步）
5. `tests/fixtures/golden_origF07_fingerprint.txt`（20 步）
6. `docs/plans/agent/P3-2A-A.md`（本文件）

未触碰：`src/boards/*`、`src/rust/*`、`src/mapper_*`、`unif.rs`、`plan.rs`、`build.rs`、执行器、dispatch、既有测试/金标、其它族文件。

---

## 六、Caveat / 迁移注意

1. **nametable `x`**：166/167/151/206/244 等不调用 `setmirror` 的板，探针未调用 `SetupCartMirroring`，`m=` 中 nametable 指针在 `reset_mapping` 默认态下呈现 `x`。该值由 legacy 探针入口决定 ⇒ Rust 迁移必须保持「不额外调用 setmirror」才能逐字通过。
2. **175 delay**：`delay` 不在 savestate chunks 中；`restore_delay1_after` 步捕捉了 `delay=1` 时 `GameStateRestore` 只部分恢复的 quirk（`$FFFC` 读回差异）。
3. **354 CHRram**：`cr=` 捕捉 `SetupCartCHRMapping(..., ram)` 参数（latchAddr bit3）路径。
4. **N625092 静态计数器**：`ass` 静态不在 state 中；通过 Reset 后对 `$80F8` 的读映射 0→1→2 捕捉其跨 Reset 延续行为。
5. **KS7010 未使用寄存器**：`creg` 与 `preg[3]` 未被代码使用，但仍出现在 state chunks 中（chunk 顺序/长度/字节已锚定）。
6. **M234 读驱动与填充依赖**：该板无写处理器，bank/preg 仅由 `$FF80-$FF9F` / `$FFE8-$FFF7` 读锁存。探针页 15 的 PRG 填充值为 `0x6F`（`^ 0x60`）用于命中 `bank&0x40` 分支；此填充是探针 ROM 夹具的一部分，迁移实现不得假设它被改变。
7. **重复场景按 UNIF 名称**：`42in1ResetSwitch`（226）、`221` 与 `N625092`（221）、`AC08`、`64in1NoRepeat`、`KS7010` 为 UNIF 名称/板码直调的独立子进程场景，不造 `.unf`。
8. **legacy 文件级 static**：每场景独立子进程隔离；与 F01/F05 同类，跨进程重复装载的 legacy 残留差异不在本锚范围内。
9. **handler / op / 板码**：迁移阶段由集成者按基线 §3.1/§3.3 分配；本锚未写 `unif.rs` sentinel、未分配 handler/op。
