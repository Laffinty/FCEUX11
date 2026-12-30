# P3 第 3 批 · Worker D 锚先行交付文档（稳定键 origH11 / origH12）

> **状态：锚先行已交付**（detached worktree `build/wt-b3d`，基于 main @ `23c226c`）
> 提交：见本 worktree `git log --oneline -1`（探针 + 组级测试 + 两份 golden + tests/CMakeLists.txt 追加注册 + 本文件）
> 约束：**未迁移任何板、未改产品源码、未分配 handler/op/板码、未新增 byte-diff case、未改 A1 名单、未 push、未建分支**
> 验证：全量构建 EXIT=0 · `ctest -LE perf` **98/98** 全绿 · `cargo test -p fceux11-mapper/-formats/f11qa --lib` 不回归 · license **EXIT=0** · 探针非 capture **452/0** · 变异 **9/9** 闭合

---

## 一、稳定键 ↔ 当前族号映射

> 文件名 / golden 键 / 探针表一律使用 `origHxx`，不使用生成器当前族号作文件名。

| 稳定键 | 当前族号 | legacy 板文件 | 场景数 | 步数 | 断言数 |
|---|---:|---|---:|---:|---:|
| `origH11` | F33 | `src/boards/68.cpp`（iNES 68） | 1 | **45** | 45 |
| `origH12` | F34 | `src/boards/sachen.cpp`（iNES 133,136,137,138,139,141,143,145,146,147,148,149,150,160,243 共 15 面） | 15 | **400** | 400 |
| **合计** | | **2 个 legacy 板文件 / 16 个 BoardKind** | **16** | **445** | **452** |

- 探针 `tests/f11qa/boards/mapper_b3d_anchor_probe.h`：`ScenarioDef` 表按稳定键分族，16 个 `BoardKind`（M68 + 15 个 sachen 面，每个 iNES 面一个 BoardKind）。
- 组级测试 `tests/f11qa/boards/mapper_b3d_anchor_test.cpp`：拉取两个 `kFamilies` 文件逐 step 比对。
- 校验断言 = 445 步（label + snapshot 逐字）+ 6 条结构断言（每族 3 条：golden 可读非空 / 场景数 / 总步数）+ 1 条 `children_ok` = **452**（`Passed: 452 / Failed: 0`）。
- **资源需求（留给迁移阶段，本 worker 不落任何资源）**：见 §七——重点：**sachen 需 23 cells，框架上限 24 ⇒ 只剩 1 格余量**。

---

## 二、锚来源与捕获（legacy 基线 `23c226c`）

- **legacy 来源**：main @ `23c226c` 的未迁移 legacy 板实现：`src/boards/68.cpp`（`Mapper68_Init`，声明在 `ines.h`）与 `src/boards/sachen.cpp`（15 个 `*_Init`，声明在 `unif.h`）。
- **捕获命令**（cwd = `tests`）：
  ```powershell
  $env:Path = 'D:\Documents\GitHub\FCEUX11\vcpkg_installed\x64-windows\bin;' + $env:Path
  $env:FCEUX11_MAPPER_B3D_CAPTURE='1'
  ..\..\build\wt-b3d-build\tests\fceux11_mapper_b3d_anchor_test.exe
  ```
- **产物（两份族独立 golden，捕获后冻结）**：
  - `tests/fixtures/golden_origH11_fingerprint.txt`（45 步 / 1 场景）
  - `tests/fixtures/golden_origH12_fingerprint.txt`（400 步 / 15 场景）
- **非 capture 复跑**：`Passed: 452 Failed: 0`（EXIT=0）。
- **子进程隔离**：父进程通过 `std::system` 拉起自身 `--scenario <name> --out <tmp>`；子进程 `fceu11::Initialize()` 后清空 `GameHBIRQHook/GameHBIRQHook2/PPU_hook/GameStateRestore`，随后 `ResetCartMapping()` + `SetupCartPRGMapping/SetupCartCHRMapping` → 板 `Init` → Power/Reset → 写读序列 → `GameStateRestore(0)` → `FCEUSS_SaveMS`。**sachen.cpp 的 `cmd/dip/latch[]/type/WSync` 是文件级 static 且 15 面共享 ⇒ 每面一个独立子进程，绝不跨面污染**。
- **UNIF 名称处理**：所有 sachen Init 符号都在 `unif.h` 中声明，**直接调用 legacy Init 符号，不造 `.unf` 夹具**；`Mapper68_Init` 在 `ines.h`。
- **探针夹具 PRG/CHR 填充**：PRG 4 MiB、2 KiB 页字节 `(((i>>11)&0xFF) ^ 0x60)`；CHR 2 MiB、1 KiB 页字节 `(((i>>10)&0xFF) ^ 0xA5)`。
- **快照字段（沿用 P3-2A 并做两处扩展，已写入 golden 注释头）**：
  - `p=`：20 个 CPU 2 KiB 页（`$6000-$FFFF`）为 `<chip>:<2KiB页号>`；chip `0`=PRG 缓冲、`1`=PRG1（本组未用），**新增 `w:<2KiB页号>` 识别 mapper 68 的 WRAM chip 0x10**（`SetupCartPRGMapping(0x10,...)` 挂在 `$6000`）；页指针越界为 `----`。
  - `c=`：8 个 CHR 1 KiB 页索引（越界 `----`）。
  - `m=`：**扩展**为 4 个逗号 token + `:` + `PPUNTARAM` hex：token 为 `0`（NTARAM）/`1`（NTARAM+0x400）/`x`/`c<hex 1KiB页>`（CHR 缓冲内的 1 KiB 页，**用于区分 M68NTfix bit4 把 nametable 映进 CHR 的 4 个 case**）。
  - `cr=`：`CHRram[0..1]`；`i=`：`FCEU_IQEXT` 线电平（本组板不驱动 IRQ）；`r=`：板稳定读地址经已安装读处理器的返回值（默认/null 处理器打 `--`）；`rv=`：显式读步返回字节；`k=`：savestate chunks 按注册顺序 `tag:hex`（含 ORDER/LEN/BYTES；无 chunks 的 TCA01 为空）。
- **init / power_hooks 步**：`init` 记录 `pw/rs/restore` 标志 + **42 个探针地址**（较 P3-2A 的 34 个扩展，覆盖 `$4100/$4102/$4103/$4200/$4300/$4500/$5000/$5FFF/$6000..$6004/$8000..$8102/$9000/$9FFE/$9FFF/$D000/$F000/$FC00` 等）的读/写处理器指针等价类（`-` 为 null，不同处理器按首次出现顺序赋字母 `A/B/...`）；`power_hooks` 记录 Power 后安装窗口。

### 2.1 逐场景步数与覆盖清单

**origH11（F33，`src/boards/68.cpp`，`Mapper68_Init`，1 场景 45 步）**

| 场景 | 步数 | 覆盖要点 |
|---|---:|---|
| `68` | 45 | **CHR 窗 `$8000-$BFFF`**：`chr_reg[(A>>12)&3]` 四寄存器写 + `$8FFF/$BFFF` 别名；**NT 窗 `$C000/$D000`**：`nt1/nt2` 写 + `$CFFF/$DFFF` 别名；**MIRR 窗 `$E000-$EFFF`**：`setmirror` case 0..3、bit4（`0x10..0x13`）走 `M68NTfix` 把 nametable 映进 CHR 的 4 个 case（`m=c<page>` 区分）、`0x1F`、`0x20`（bit4 复位回普通 mirror）；**ROM 窗 `$F000-$FFFF`**：`prg_reg=V&7`、`kogame=((V>>3)&1)^1`（`0x03/0x7B/0x05/0x01`）+ `$FBFF` 别名；**`$6000` M68WriteLo**：`V==0` 重置 `count` 并重同步 PRG、`V!=0` 保留 count；**`$6001/$6005/$7FFF` CartBW 写 WRAM**（`p=w:0`）；**`M68Write` 的 `$8000` 读增量**：显式 `rd` 读 `$8000` 两次 → `count` 递增，循环读到 `count==1783` → `state_count1783` → 再读一次到 `1784` 触发重同步 → `state_count1784`；`restore`（corrupt→`GameStateRestore(0)`）；chunks `WRAM(8192)/NT1(1)/NT2(1)/MIRR(1)/PRG(1)/KGME(1)/CNT(4)/CHR(4)`。 |

- 说明：`read_addrs` 对 M68 只取 `{0x6000, 0xC000, 0xFFFF}`，**故意避开 `$8000`**（`M68Read` 会自增 `count`），读增量由显式 `rd` 步覆盖。

**origH12（F34，`src/boards/sachen.cpp`，15 场景 400 步）**

| 场景 | 步数 | legacy Init | 覆盖要点 |
|---|---:|---|---|
| `133` | 21 | `SA72008_Init`（SAPower） | 写窗 `$4100-$5FFF`，仅 `(A&0x100)!=0` latch：`$4100` 写 `07/04/80/7F/01/FF`；`$4200` 空转（无 `0x100`）；`$41FF/$4300/$5FFF` 触发；窗外 `$4000/$6000/$7FFF`；chunks `LATC(1)`；restore。 |
| `136` | 21 | `TCU02_Init` | `TCU02Write $4100-$FFFF`，`(A&0x103)==0x102` 才 latch，`latch=V+3`（uint8 回绕：`00→3F→01→02`）；`$4100/$4103/$8002/$4000` 不匹配；`$4302/$8102` 别名匹配；**读**：`$4100` 精确地址返回 `(latch&0x3F)|(DB&0xC0)`（新进程 DB=0，`rd` 钉住 `latch=3` 与 `latch=3F` 两态），`$4101` 无读处理器（`--`）；chunks `LATC(1)`；restore。 |
| `137` | 36 | `S8259D_Init` | 共用 `S8259A/B/C/D` 写者：`A&=0x4101`；`$4100` 设 `cmd=V&7`（不 sync），其余地址写 `latch[cmd&7]` 并 `sync`；latch0..7 顺序填值、每个 latch 写 `0xFF` 覆盖各 bank 掩码、`cmd=0xFF`；`$5FFF/$7FFF` data、`$4500` cmd 别名、`$40FF/$8000` 窗外；chunks `LATC(8)/CMD(1)`；restore。 |
| `138` | 36 | `S8259B_Init` | 同 137 序列（独立子进程隔离 static）；type 掩码/映射分支不同。 |
| `139` | 36 | `S8259C_Init` | 同 137 序列。 |
| `141` | 36 | `S8259A_Init` | 同 137 序列。 |
| `143` | 17 | `TCA01_Init` | **无写处理器、无 state chunks（`k=` 空）、无 GameStateRestore（`restore_after==corrupt`）**；读窗 `$4100-$5FFF`（`(A&0x4100)==0x4100`）返回 `(DB&0xC0)|((~A)&0x3F)`：`rd $4100/$4101/$413F/$41FF/$5000/$5FFF`（后两者走 DB 分支）；写 `$8000/$4100/$6000` 全 noop。 |
| `145` | 21 | `SA72007_Init`（SAPower） | 同 133 写序列。 |
| `146` | 21 | `SA0161M_Init`（SAPower） | 同 133 写序列。 |
| `147` | 18 | `TCU01_Init` | `TCU01Write $4100-$FFFF`，`(A&0x103)==0x102` latch：`$4100/$4103/$8002/$4000` 不匹配，`$4102` 写 `80/24/FF`，`$4302/$4106/$8102` 别名；chunks `LATC(1)`；restore。 |
| `148` | 17 | `SA0037_Init`（SADPower） | 写窗 `$8000-$FFFF` 恒 latch：`$8000` 写 `80/08/07/10`、`$9FFF 7F`、`$FFFF FF`；窗下 `$7FFF/$4100/$6000` 走 null 处理器；chunks `LATC(1)`；restore。 |
| `149` | 17 | `SA0036_Init`（SADPower） | 同 148 序列。 |
| `150` | 45 | `S74LS374N_Init` | 写者 `$4100-$7FFF`（`$4100` 设 `cmd=V&7`，其他地址写 data）：case 2/4/5/6/7 全量 + case 1/3 仅 `sync`、`cmd=0xFF` mask、`$5FFF/$5000` data、`$4500` cmd 别名、`$40FF/$8000` 窗外；**读** `$4100` 返回 `((~cmd)&0x3F)^dip`（`rd` 在 cmd0/dip0、cmd2、reset1、reset2、cmd3 步）；**Reset×2**：`dip^=1` 且清 `latch[0..4]` 但保留 `cmd`（`reset1_dip1`→`reset2_dip0`）；chunks `LATC(5)/CMD(1)/DIP(1)`；restore。 |
| `160` | 21 | `SA009_Init`（SAPower） | 同 133 写序列。 |
| `243` | 37 | `S74LS374NA_Init` | 写者 `$4100-$7FFF`：case 0（`latch0=0,latch1=3`）、case 2（`latch3=(V&1)<<3`）、case 4（`latch1=(latch1&6)|(V&3)`）、case 5（`latch0=V&1`）、case 6（`latch1=(latch1&1)|latch3|((V&3)<<1)`）、case 7（`latch2=V&1` 驱动 mirror V/H）；case 1/3 无 case 仅 `sync`；`cmd=0xFF`、`$5FFF/$4500` 别名、`$40FF/$8000` 窗外；**本面无读处理器**（`r=--,--`）；chunks `LATC(5)/CMD(1)`（无 DIP）；restore。 |

---

## 三、特殊 legacy 怪癖（迁移必须逐字保持）

1. **sachen 文件级 static**：`cmd/dip/latch[]/type/WSync` 为 `sachen.cpp` 文件作用域 static，15 面共享 ⇒ 每面独立子进程隔离；迁移实现须对应到每板独立状态（且 state chunks 语义/顺序一致）。
2. **SAPower 写窗与 latch 条件**：`SAPower` 板（133/145/146/160）挂写处理器 `$4100-$5FFF`，但 `SAWrite` **仅 `(A&0x100)!=0` 才 latch**：`$4200` 空转（无 0x100）；`$4100/$41FF/$4300/$5FFF` 触发。迁移不能简化为「窗口内全 latch」。
3. **SADPower 写窗**：`SA0036/SA0037`（149/148）写窗为 `$8000-$FFFF`（`SADWrite` 恒 latch），`$7FFF` 以下落到 null。
4. **TCU01/TCU02 latch 条件**：`(A & 0x103) == 0x102`，`$4302/$8102` 别名匹配、`$4100/$4103/$8002` 不匹配。**TCU02 `latch = V + 3`（uint8 回绕）**；`TCU02Read` 仅精确 `$4100` 钉住（返回 `(latch&0x3F)|(DB&0xC0)`，新进程 DB=0）；`$4101` 无读处理器。
5. **TCA01 无状态/无恢复**：无写处理器、**注册 0 个 state chunk**（`k=` 空）、无 `GameStateRestore`（`restore_corrupt == restore_after`）；读窗 `$4100-$5FFF` 返回 `(DB&0xC0)|((~A)&0x3F)`。
6. **S8259 / S74LS374N / S74LS374NA 写地址折叠**：写者先 `A &= 0x4101`；`$4100` 设 `cmd`（不 sync），其余任何折叠到 `$4101` 的地址（如 `$5FFF/$7FFF/$4500`）写 `latch[cmd&7]` 并 `sync`；`$4500` 是 cmd 别名（`(A&0x4101)==0x4100`）；`$40FF`（折叠 `$4001` 走 data 分支？实测为窗外/未命中）与 `$8000` 由快照钉住。
7. **S8259 type3 CHR 分支**：`S8259` type 3 在循环内 `setchr4(0x1000, ~0)`，type 0/1/2/3 的映射差异由 137/138/139/141 各自快照钉住。
8. **S74LS374N Reset 语义**：`dip ^= 1` 且清 `latch[0..4]`，**保留 `cmd`**；读返回 `((~cmd)&0x3F)^dip`。
9. **S74LS374NA 空 case 与未写 latch**：`cmd` 1/3 无 case（仅 sync）；`latch[4]` 从未被写但在 chunks 中固定为 0；case7 `latch2=V&1` 只取 0/1。
10. **SAPower / TCA01 不调 `setmirror`**：`m=x,x,x,x:00`（探针未调 `SetupCartMirroring`，`vnapage` 在默认态）；迁移须保持「不额外调用 setmirror」。
11. **mapper 68（origH11）**：
    - **`$6000` 走 WRAM chip 0x10**（`SetupCartPRGMapping(0x10,...)`）且 `M68WriteLo` 在 `V==0` 时重置 `count` 并重同步 PRG；`V!=0` 保留 count。
    - **`M68Read` 在 `$8000-$BFFF` 自增 `count`**，`count==1784` 时执行 `setprg16r(0, ...)` 重同步（读回 `$8000` 字节由 PRG 映射决定，随 count 步增）；锚通过 `rd` + `state_count1783/1784` 钉住该阈值。
    - **PRG chip 1 不映射（loader-faithful）**：`prg_ptr()[1]` 为 null ⇒ `Sync()` 中 `kogame` 的 chip-select 分支与 `count==1784` 的 `setprg16r(0,...)` 在**映射层面行为惰性**；锚通过 `k=CNT`、`KGME` 与 WRAM 引脚覆盖这两处状态，**165/243 之类板级映射差异不属本锚**。
    - **M68NTfix（`MIRR` bit4）**：`m=` 的 `c<page>` token 钉住 nametable 映进 CHR 的 4 个 case（`0x10..0x13`）与 `0x1F`/`0x20` 回退。
    - **M68 的 `$8000` 读增量**：`read_addrs` 故意避开 `$8000`，避免快照本身扰动 `count`。
12. **SetWriteHandler / ReadHandler 未设置地址**：子进程未设置地址为 null（`read()` 返回 `0xEE`）；`snapshot r=` 对 null 处理器打 `--`（与 P3-2A 一致）。
13. **`S74LS374N` 的 `latch[4]` 与 `S74LS374NA` 的 `latch[4]`**：N 版 case4 写 `latch[4]=V&4`；NA 版 `latch[4]` 恒 0（chunks 中仍占位）。

---

## 四、变异体验证（9/9 实跑闭合，最终无残留）

> 每条变异均注入 → 增量构建 → 非 capture 运行确认变红 → **按字节还原**（哈希核对）→ 重建复跑确认 **452/0** 绿。M1/M4/M9 改探针头，M2/M3 改 legacy `68.cpp`，M5–M8 改 legacy `sachen.cpp`（改后还原，`git diff -- src` 为空）。
> 原文哈希：`68.cpp` `86B1744CC4071100E7C83636E3E05F567729E9BEF2045CFD34738BA04570462F`；`sachen.cpp` `F07F168010EA3594D8F362189AAC3B4B6737250873B37C27AAF2C0E0B28BD019`；探针头 `7605925064CD602720A1C7B616361E551EC7E05EDC3D27F4BD8F4B8207FD02A9`（还原后三者哈希均一致）。

| # | 注入点 | 注入内容 | 实跑红读数（Passed/Failed） | 还原后 |
|---|---|---|---:|---|
| M1 | 探针（origH11 68）| `w(0x8000, 0x12)` → `w(0x8000, 0x13)` | 448 / 4 | 452/0 |
| M2 | legacy `src/boards/68.cpp` | `(A >> 12) & 3` → `(A >> 13) & 3`（CHR 寄存器选择） | 413 / 39 | 452/0 |
| M3 | legacy `src/boards/68.cpp` | `count++` → `count += 2`（M68Read 增量） | 450 / 2 | 452/0 |
| M4 | 探针（origH12 136）| `w(0x4102, 0x3C)` → `w(0x4102, 0x3D)` | 449 / 3 | 452/0 |
| M5 | legacy `src/boards/sachen.cpp` | `case 2: setmirrorw(0,1,1,1)` → `setmirrorw(0,0,1,1)` | 442 / 10 | 452/0 |
| M6 | legacy `src/boards/sachen.cpp` | `S74LS374NReset` 内 `dip ^= 1;` → `dip = 0;` | 449 / 3 | 452/0 |
| M7 | legacy `src/boards/sachen.cpp` | `S74LS374NA` case6 `((V & 3) << 1)` → `(V & 3)` | 433 / 19 | 452/0 |
| M8 | legacy `src/boards/sachen.cpp` | `S8259` type3 `setchr4(0x1000, ~0)` → `setchr4(0x1000, 0)` | 419 / 33 | 452/0 |
| M9 | 探针（origH12 133）| 删除一步 `w(0x4000,0x55); snap("w4000_outside");` | 61 / 387（结构步数断言失败） | 452/0 |

---

## 五、门禁读数（最终树实测）

| 门禁 | 读数 |
|---|---|
| 全量构建（`build/wt-b3d-build`，Ninja `all`，含主程序 `fceux11.exe` 与全部测试目标） | **EXIT=0**（120 个目标，[119/120] 完成；日志 `build/wt-b3d-build/b3d_build_all.log`） |
| `ctest -LE perf -j 1 --output-on-failure` | **98 / 98 passed, 0 failed**（Total 208.77 s，CTEST_EXIT=0；含 Test #99 `mapper_b3d_anchor_test` Passed 3.96 s）。注：首轮 `-j 2` 为 97/98——`crash_once_test` 在并行负载下超时 180 s（与本组改动无关），单独重跑 Passed 24.33 s，`-j 1` 全量复跑全绿 |
| `cargo test -p fceux11-mapper --lib` | **547 passed / 0 failed**（不回归） |
| `cargo test -p fceux11-formats --lib` | **171 passed / 0 failed**（不回归） |
| `cargo test -p f11qa --lib` | **185 passed / 0 failed**（不回归） |
| `python scripts/license_headers/check.py` | scanned **706** / allowed(whitelist) **58** / **EXIT=0** |
| 探针非 capture（`fceux11_mapper_b3d_anchor_test.exe`） | **Passed: 452 / Failed: 0**（EXIT=0） |
| golden 自检 | 两份文件 MISS=0 / NOSTATE=0，步数与 `scene` 头一致（45 / 400） |


---

## 六、共享文件改动（追加式最小改动）

仅修改 1 个共享文件：
- `tests/CMakeLists.txt`：在 `if(FCEUX11_ENABLE_RUST)` 的 `endif()`（原 1658 行）之后、v2.0.8 r9 PATH 块之前**以 CRLF 追加 16 行**，注册 `fceux11_mapper_b3d_anchor_test` 目标（源文件 + 探针头依赖 + `git_info_stub.cpp`）与 ctest `mapper_b3d_anchor_test`（WORKING_DIRECTORY `tests`）。

新增文件（均在 worktree 内）：
1. `tests/f11qa/boards/mapper_b3d_anchor_probe.h`（GPL 头；16 BoardKind / 16 场景）
2. `tests/f11qa/boards/mapper_b3d_anchor_test.cpp`（GPL 头；子进程驱动 + 两族 golden 比对）
3. `tests/fixtures/golden_origH11_fingerprint.txt`（45 步 / 1 场景）
4. `tests/fixtures/golden_origH12_fingerprint.txt`（400 步 / 15 场景）
5. `docs/plans/agent/P3-3A-D.md`（本文件）

未触碰：`src/boards/*`、`src/rust/*`、`src/mapper_*`、`unif.rs`、`plan.rs`、`build.rs`、执行器、dispatch、`mapper_cases/`、`tests.json`、A1 名单、`CHANGELOG.md`、`AGENTS.md`、版本号、主计划、协议、派活文档。

---

## 七、留给迁移阶段的资源需求（只列需求，本 worker 不落任何资源）

> 口径取自派活文档 §一 与协议 r8 基线；具体 id/槽位由集成者分配。

| 资源 | origH11（F33，`68.cpp`） | origH12（F34，`sachen.cpp`） | 备注 |
|---|---:|---:|---|
| handler id 需求 | 3 | 11 | 合计 20；按派活表口径 |
| **cells 需求** | **3** | **23** | **框架 cells 上限 24 ⇒ sachen 仅剩 1 格余量，迁移期不可在此基础上再加 cell** |
| plan 需求 | 0 | 4 | sachen 4 个 plan 分支族（按基线） |
| op 需求 | 0 | `SetMirrorW`（op 9）与 mirror 写 | 派活表标注 `B-op9-mirrorw`；无其他新 op kind 需求 |
| UNIF sentinel 板码 | 无 | 无 | 均为 iNES 面；不分配板码 |
| A1 名单 | 68 已注册、不在名单 | **243 当前未注册**，在 `tests/f11qa/boards/mapper_load_test.cpp` 的 `kUnregisteredBoardPowerMappers` 内；迁移注册 243 后须移除该名单条目（其余 133/136/137/138/139/141/143/145/146/147/148/149/150/160 已注册） | 本锚**未动 A1 名单** |
| byte-diff case | 建议 1 个（68） | 建议 1 个（sachen 族代表面） | 本 worker 未新增；由迁移阶段按流程添加 |
| 门禁 | 新增 `mapper_b3d_anchor_test`（已注册） | 同左 | 迁移族须逐字通过冻结的 golden（不得重捕获） |

---

## 八、Caveat / 迁移注意

1. **禁止重捕获**：两份 golden 为 legacy 基线 `23c226c` 冻结指纹；迁移实现须逐 step 逐字通过（`FCEUX11_MAPPER_B3D_CAPTURE` 仅用于 legacy 捕获，迁移期不得置位）。
2. **cells 余量告急**：sachen 需 23 个 cell，框架上限 24 ⇒ 迁移期只能用 23 格，**只剩 1 格余量**；必须在迁移设计中避免额外 cell 分配。
3. **243 的 A1 名单**：迁移注册 243 的板级 Power 后须同步移除 `mapper_load_test.cpp` 的 A1 未注册名单条目（本锚不动）。
4. **M68 的 1784 重同步与 `kogame`**：在当前 loader-faithful 映射（PRG chip 1 未映射）下 `Sync()` 的 `setprg16r(0,...)` 与 chip-select 为映射层惰性；锚通过 `CNT`/`KGME` 状态体与 WRAM 引脚钉住，迁移实现须保持相同状态机（含 `M68WriteLo` `V==0` 清 count、`M68Read` 自增）并在映射层同构，否则 `state_count1783/1784` 步会红。
5. **sachen 的读处理器缺失面**：`243`（S74LS374NA）无读处理器（`r=--,--`）、`TCA01` 无写处理器/无 chunks/无 restore——迁移时不要「补齐」这些 legacy 缺失面，否则 golden 会红。
6. **探针入口约定**：与 P3-2A 一致——未调用 `SetupCartMirroring`，`vnapage` 默认态决定不调 `setmirror` 板的 `m=x,x,x,x:00`；各板 `Init` 里的 `info` 参数（`mapper_number`、`submapper=0`、`battery=0`、`mirror=0`）由探针表固定。
