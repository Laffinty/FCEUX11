# FCEUX11 — mapper 全量 Rust 迁移 · P2-0 · S1（本机构建依赖跟踪）+ S2（试点三板可表达性预勘察）

> **状态：S1 已完成 · S2 完成（只读勘察）· 未改任何产品源码 · 未迁任何板**
> 计划主线：`docs/plans/FCEUX11-mapper全量Rust迁移-构建计划-2026-12-26.md`（r14）
> 前序：P1-0..P1-5 全部完成（r6–r12）· CI #250 绿（`0a088aa`）· 中期评估（2026-12-27）定「先做 S1+S2 再进 P2」，业主采纳
> 记录日期：2026-12-27

---

## 〇、结论

1. **S1 · 本机构的 ninja 头依赖跟踪已修复**（仅修本地 `build/` 配置 + 给出配方，不动产品源码）：根因是 CMake 4.3.1 在本机（中文 locale）把 cl 的 `/showIncludes` 输出（UTF-8）按 ANSI 码页解码，`CMake{C,CXX}Compiler.cmake` 里的 `CL_SHOWINCLUDES_PREFIX` 写成乱码，ninja 永远匹配不到依赖行 ⇒ `ninja -t deps` 全为 `#deps 0`。修正前缀为 `注意: 包含文件:  ` 并重新配置后，实测 `#deps 58` 且包含 `../src/mapper_rust_exec.h`。
2. **S2 · 试点三板可表达性结论**：
   - **mapper 90（含同文件 209/211 + UNIF TEK90）**：现有 rev-6 面 + op 1..=23 **可完全表达**（C1 tick / C3 hook2 + 全地址 PPU 事件 / NT 域 `setntamem` / 18 个 cells ≤ 24）⇒ **可立即开工**。
   - **vrc6（mapper 24，同文件 26）**：映射/IRQ/状态面可表达；**音频面存在两个 rev-6 面缺口**（GAP-V1 时间基准 `nesincsize`/`soundtsinc` 拿不到；GAP-V2 mid-frame 写寄存器即刷新）。⇒ **音频可表达性取决于业主对 ABI/薄壳的裁决**，就是 P2「可表达性结论」要回答的东西。
   - **mmc5（及 UNIF EKROM/ELROM/ETROM/EWROM）**：**当前框架不可表达**（三个硬缺口：cells 需求 38 > `MAX_CELLS` 24；`mmc5_bg_vpage`/`mmc5_spr_vpage` 指针表无 op；`FFCEUX_PPURead/Write` + `MMC5_hb` + `MMC5Hack*` 全局是 PPU 热路径的反向耦合）。⇒ **候选「显式登记不迁」（Q1 允许类，需业主逐条确认）**，或另立引擎面扩张立项。

---

## 一、S1 · 本机构建依赖跟踪（只修 build 目录，不改产品源码）

| 项 | 内容 |
|---|---|
| 症状 | 本地 `build/`：`build.ninja` 无 `/showIncludes`，`ninja -t deps <obj>` = `#deps 0` ⇒ 改共享头（`mapper_rust_exec.h` / `mapper_rust_bridge.h` / 生成头）后仅改源文件者重编，旧测试二进制会假绿/假红（CI #249 的旧断言因此本机漏检；另 3 个旧 `Env` 布局测试 obj 重链后段错误） |
| 根因 | `CMakeFiles/4.3.1-msvc1/CMakeC{C,CXX}Compiler.cmake` 里 `set(CMAKE_CXX_CL_SHOWINCLUDES_PREFIX "娉ㄦ剰: 鍖呭惈鏂囦欢:  ")`（乱码），`rules.ninja` 的 `msvc_deps_prefix` 二次乱码。实测 `cl /showIncludes` 输出的是 **UTF-8** 字节 `e6b3a8e6848f3a20 e58c85e590abe69687e4bbb63a2020`（`注意: 包含文件:  `）；CMake 检测时按 ANSI 码页解码 → 前缀永不匹配 |
| 修复 | 把两份 `CMake{C,CXX}Compiler.cmake` 的 `CL_SHOWINCLUDES_PREFIX` 改回 `注意: 包含文件:  `（UTF-8）→ `cmake -S . -B build` 重新配置 → `rules.ninja` 的 `msvc_deps_prefix` 字节正确。实测：touch 一个测试 `.cpp` 后其 obj `#deps 58`，包含 `../src/mapper_rust_exec.h` |
| 新 build dir（P3 并行各 agent）配方 | 配置后先验 `ninja -t deps <任一含头 obj>`：若为 `#deps 0`，执行上面的前缀修正 + 重跑 `cmake -S . -B <dir>`（逐字步骤见 §一.1）。**CI 是干净英文 locale 构建，不受影响** |
| 纪律 | 仍保留：改共享头后本地须保证全源重编（依赖跟踪修好后 ninja 会自动做；若使用未修前缀的 build dir，则必须刷新全源 mtime） |

### 一.1 新 build dir 的自检与修正步骤

1. `ninja -C <dir> -t deps <任一编译过的、含工程头的 .obj>` → 正常应 `#deps N`，N > 0；
2. 若 `#deps 0`：用编辑器把 `<dir>/CMakeFiles/<ver>/CMakeCCompiler.cmake` 与 `CMakeCXXCompiler.cmake` 里 `set(CMAKE_C_CL_SHOWINCLUDES_PREFIX "…")` / `set(CMAKE_CXX_CL_SHOWINCLUDES_PREFIX "…")` 的字串改成 `注意: 包含文件:  `（UTF-8 保存），再 `cmake -S . -B <dir>`；
3. 重建任一含头 obj 后再验 `#deps` 非 0（本轮实测 `#deps 58`）。

---

## 二、S2 · 勘察口径

- 逐板读 `src/boards/{90,vrc6,mmc5}.cpp` 全文/相关段，列出：引擎调用（op 映射）、读写 handler、钩子（tick / hblank / hook2 / PPU_hook / `FFCEUX_PPURead` 等）、外设（音频）、NVRAM / cell（`AddExState` 展开到 chunk 级）、锚。
- 对照面：op kind **1..=23**（含 P1-4 新增 9/10/13 扩/22/23）、handler id **0..101**（剩余 ≥102 可用）、事件 kind **1..=4**、rev-6 入口（tick + 6 音频）、`MAX_CELLS = 24`、`MAX_PLAN_OPS = 32`、`MapperSpec` / `MapperInit` 现有字段。
- 锚盘点（`tests/fixtures/`）：`golden_mapper/vrc6.bin`、`mmc5.bin`、`mapper90.bin` 均在；`golden_wav{,_hq}/vrc6a.*`、`mmc5a.*` 均在（非静音）；P0 矩阵记 vrc6/mmc5 有 savestate 金标、90 无 savestate。

---

## 三、mapper 90（90.cpp：90 / 209 / 211 + UNIF TEK90）

### 3.1 可表达性：**完全可表达**（无新增 op / 无 ABI 变更）

| 面 | legacy 调用 | 现有能力 |
|---|---|---|
| 映射 | `setprg8` / `setprg16` / `setprg32` / `setchr8` / `setchr4` / `setchr2` / `setchr1` / `setmirror` | op 1 / 3 / 4 / 7 / 6 / 17 / 5 / 8 |
| NT 域 | `mira()` 的 `setntamem(chr_ptr[0] + ((names&CHRmask1)<<10), 0, x)` 与 `setntamem(NTARAM + ((names&1)<<10), 1, x)`（`90.cpp:84-93`） | **op 10（P1-4）**：源 = MEM_CHR0(254) / MEM_NTARAM(255)，offset、ram、page 全可表达；`CHRmask1[0]` 由 C++ 桥在现有 `MapperSpec.chr_kb`（或 `chr_banks_8k`）传入，Rust 算 `(size>>10)-1` |
| 写 handler | 8 个：`M90TekWrite`(5000-5fff) / `M90PRGWrite`(8000-8ff0) / `M90CHRlowWrite`(9000-9fff) / `M90CHRhiWrite`(A000-Afff) / `M90NTWrite`(B000-Bfff) / `M90IRQWrite`(C000-Cfff) / `M90ModeWrite`(D000-D5ff) / `M90DummyWrite`(E000-Ffff 空) | op 12 + 新 handler id ×8（当前用到 101，余量足；`DummyWrite` 也需独立 id——不能用 CartBW 代糖） |
| 读 handler | `M90TekRead`(5000-5fff：返回 `mul[0]*mul[1]` / 高字节 / `regie` / `tekker`)；`CartBR`(6000-FFFF) | op 11 + 新 id ×1（C++ 薄壳读 Rust cell 的 MUL/REGI/TEKR 计算——沿用 MMC3 既有读 handler 模式）+ CartBR(id 0) |
| CPU tick | `g_cpu.set_map_irq_hook(CPUWrap)`：`IRQMode&3==0` 时 `for(a) ClockCounter()`（`CCL` → `X6502_IRQBegin(FCEU_IQEXT)`） | rev-6 `tick(cycles) -> bool`（Rust 计数，返回是否拉高 IRQ；P1-1 已接线、G13 守卫） |
| hblank / hook2 | `GameHBIRQHook2 = SLWrap`：`IRQMode&3==1` 时 8×`ClockCounter()` | P1-3 `HookHolder.install_hb2` → 桥 thunk → `EVENT_SCANLINE2`(kind 4)（参数 scanline / scanline_ref 可忽略） |
| PPU 事件 | `PPU_hook = M90PPU`：`IRQMode&3==2` 时 `ClockCounter()`×2（`lastread != A`）；`is209` 分支改 `chr[]`（mapper 90 不走） | P1-3 `EVENT_PPU_FULL`(kind 3)：`PPU_hook` 调用点传**全地址**（`ppu.cpp:1429` `PPU_hook(RefreshAddr)`、`ppu_rendering.cpp:1260` `& 0x3fff`、pputile `0x2000\|(RefreshAddr&0xfff)`）⇒ 不截断可用 |
| reset | `info->Reset = togglie`（`tekker+=0x40`，清 `tkcom/prgb`，`tekprom+tekvrom`，不打 `mira`） | `fceux11_mapper_reset(ctx, plan)` 现有入口；`FCEU_printf("tekker=..\n")` 日志可在 C++ reset thunk 打（或登记从简） |
| IRQ 线 | `M90IRQWrite` 的 `X6502_IRQEnd(FCEU_IQEXT)`；`CCL` 的 `X6502_IRQBegin` | op 21 `IrqEnd(aux=FCEU_IQEXT)`（write 计划内）；IRQBegin 走 tick 返回 true |
| 状态 cells | `Tek_StateRegs` = **18 条**：IRQM/IRQP/IRQR/IRQC/IRQX/IRQA(1) · MUL(2) · REGI(1) · TKCO(4) · PRGB(4) · CLTC(2) · CHRL(4) · CHRH(8) · NMS0..NMS3(2 each, **RLSB**) · TEKR(1) | 18 ≤ 24 ✓；⚠️ **r3 更正**：`FCEUSTATE_RLSB` 只在 `FCEU_BIG_ENDIAN` 构建翻转 ⇒ x64 LE 下 savestate 字节是**小端**（实测 `NMS0:3412` = 0x1234）；P2-1 按小端存以逐字对齐 legacy |
| 上电 plan 容量 | 8 写 + 2 读 handler + tekprom(≤5) + tekvrom(≤8) ≈ **23 ops** | ≤ 32 ✓ |
| 锚 | `golden_mapper/mapper90.bin` + byte-diff `mapper90` | 有锚 ✓（209/211/TEK90 无锚，按 Q4 不得迁——见 3.2） |

### 3.2 家族口径提醒
- `90.cpp` 一套静态全局用 `is209`/`is211` 分三块板，且 **209 / 211 / UNIF TEK90 无锚**（Q4：无锚板不得迁）。
- ⇒ 候选路径：**只迁 mapper 90**（共享静态需保留给 209/211，或按族一起迁）。只迁 90 时 `90.cpp` 的 209/211 分叉仍在（`is209=0`），Rust 侧只要 `is211=0` 分支即可；但 `Mapper90_Init` 与 `Mapper209_Init`/`Mapper211_Init` 共用静态，需把静态拆到 Rust 后 legacy 209/211 失去 90 的静态吗？→ **实际必须拆文件：90 走 Rust 桥（新 Init），209/211 仍走 legacy（它们共享的静态在 legacy 文件保留一份副本，is209/is211 分支各自维护）**——即 `90.cpp` 的 `Mapper90_Init` 改为蹦床、`Mapper209_Init`/`Mapper211_Init` 留 legacy 自用（但这样 90 的 legacy 代码块删不掉，净收益减半）。⚠️ **更干净的是同族一起迁 209/211，但 Q4 要求先补锚**。⇒ 这条是 P2 开工前需要业主定的执行切分（见 §六 D3）。

---

## 四、vrc6（vrc6.cpp：mapper 24 / 26；NSFVRC6 未注册）

### 4.1 可表达部分

| 面 | legacy | 现有能力 |
|---|---|---|
| 映射 | `Sync()`：`setprg16(8000)` / `setprg8(c000)` / `setprg8(e000,~0)` / 8×`setchr1` / `setmirror`；（26 还 `setprg8r(0x10,6000,0)`） | op 3 / 1 / 5 / 8 / 2 |
| 写 handler | `VRC6Write`（8000-FFFF，含音频寄存器 9000-B002 的 `VRC6SW` 与 IRQ `F000-F002`） | op 12 + 新 id ×1；IRQ `X6502_IRQEnd` → op 21 |
| 读/写默认 | `SetReadHandler(6000-FFFF, CartBR)` / `SetWriteHandler(6000-7FFF, CartBW)` | op 11/12 + id 0 |
| CPU tick | `g_cpu.set_map_irq_hook(VRC6IRQHook)`（`IRQa` 时按 `IRQMode` 走 CPU 周期或 341 分频计数，`X6502_IRQBegin`） | rev-6 `tick(cycles)->bool` |
| CheatRam | `FCEU_CheatAddRAM(WRAMSIZE>>10, 0x6000, WRAM)`（24：`WRAMSIZE=0`/`WRAM=null` → legacy 内 `s<=0` 早退 no-op） | op 13（24 不发 op，避免源为空硬错；26 发 `aux=0`） |
| cells | 10 mapper chunk（PRG2/CHR8/MIRR1/IRQA/IRQD/IRQL/IRQC4/CYCC4/IRQM1）+ 音频 **PSG1(8)/PSG2(4)** | **12 ≤ 24 ✓**；⚠️ chunk 顺序 = PSG1, PSG2, PRG, CHR, MIRR, IRQA, IRQD, IRQL, IRQC, CYCC, IRQM（legacy `VRC6_ESI()` → `region_changed()` 先注册 PSG 状态，再 `AddExState(&StateRegs)`） |
| 锚 | `golden_mapper/vrc6.bin`、byte-diff、savestate、`golden_wav{,_hq}/vrc6a.*`（LQ/HQ 非静音） | 齐 ✓ |

### 4.2 **GAP-V1 · 音频时间基准未暴露给 Rust（rev-6 音频面缺口）**

- legacy VRC6 合成直接读引擎全局：`nesincsize`（`sound.cpp:1755` = `(1<<17)*CPU/(SndRate*16)`，量级 ≈ 2×`soundtsinc`）与 `soundtsinc`；`do_sqv` 用 `nesincsize` 做 `vcount -= nesincsize; while(vcount<=0){vcount+=freq;...}`（`vrc6.cpp:217`），`do_sawv` 同样（`:264`）。
- rev-6 音频入口：`audio_fill(ctx, count, out)` 只传 `count = end = (SOUNDTS<<16)/soundtsinc`；`audio_region_changed(ctx)` **无参数** ⇒ Rust 在初始化 / 采样率切换（`FSettings.SndRate` 变化 ⇒ `RChange`）时都拿不到 `nesincsize` / `soundtsinc`。
- ⇒ **P2 必须在下列方向中选一**（D1，需业主裁决）：
  - **(A) 加性 ABI（rev 7）**：新增一个只读入口（如 `fceux11_mapper_audio_set_timing(ctx, soundtsinc, nesincsize)`，由桥在 `region_changed` 前/后调用）或给音频入口加时间基准；显式推翻 P1-0 的「不再 rev 7」（加性、不改既有 7 个签名与全部布局）。
  - **(B) 薄壳例外**：芯片状态进 Rust，**合成与时间基准留 C++**（与 Q2 已给 VRC7 的「状态迁 Rust、合成留 C++」同类），需扩展 Q2 例外名单。
  - **(C) 登记 vrc6 不迁**（Q1 显式不可迁类，但 vrc6 锚最全，代价大）。
  - **(D) 桥层 hack**：借 `MapperSpec` 已有字段传步长 + 桥在 `region_changed` 时通过现有入口旁路……（无干净路径；仅作记录，不推荐）。

### 4.3 **GAP-V2 · mid-frame 写寄存器即刷新（legacy 行为）**

- `VRC6SW`（`vrc6.cpp:471-478`）每次写 `$9000-$B002` 后立刻 `run_sfun(0/1/2)` → `do_sqv`/`do_sawv` 用**当前 `SOUNDTS`**（`g_cpu.sound_timestamp_ref()+soundtsoffs`，随 CPU 指令推进）算出 `end` 并填到当前点（LQ）；HQ 下 `do_sqv_hq`/`do_sawv_hq` 直写 `WaveHi` 到 `SOUNDTS`（`:233/:237`）。
- Rust 的 `write` 入口只有 `(addr, val, bus_value, plan)`，**没有时间参数**；若不在写时刷新，帧末 `audio_fill` 会把新寄存器值回填整段 `[cvbc, end)` ⇒ 与 legacy 的逐样本结果不一致（`golden_wav` 采样比对会红）。
- 候选：**桥层 flush**——C++ 的 `VRC6Write` thunk 在转发写后，用当前 `end`/`SOUNDTS` 立即调 `fceux11_mapper_audio_fill`（或 `audio_hi_fill`）刷出 `[cvbc, now)`（与 legacy 写后刷新同序）；需在 P2 实测与 legacy 逐样本一致（包括 LQ 的 `count=end&0xF` 残差语义、HQ 的 `WaveHi` 直写与 `hi_sync`）。若桥层 flush 不能逐样本对齐，则并入 D1 的 (A)/(B)。

---

## 五、mmc5（mmc5.cpp：5 + UNIF EKROM/ELROM/ETROM/EWROM）

### 5.1 **GAP-M1 · cells 超限：38 个 savestate chunk > `MAX_CELLS = 24`**

`GenMMC5_Init` 展开到 **chunk 级**：
- `ERAM`(1024) · `SPLM` · `SPLS` · `SPLP` · `5130` = 5；
- `AddExState(MMC5_StateRegs, ~0, 0, 0)` 的 33 条：`PRGB` `CHRA` `CHRB` `WRMP` `WRME` `ABMD` `IRQS` `IRQE` `CHRM` `NTAM` `NTFL` `ATFL` `IRQR` `LCTR` `PSIZ` `VSIZ` `MUL2` `WRPR` `MEMI` `SDW0` `SDW1` `SDEV` `SDEN` `SDRU` `SDRW` `SDRC` `DCT0` `DCT1` `BC00` `BC01` `BC02` `VCT0` `VCT1`；
- **合计 38**（WRAM 另由桥独立注册）> 24。
- P0 容量表把 `AddExState(MMC5_StateRegs)` 按 **1 个调用点** 计 ⇒ 低估。⇒ 要迁 mmc5，必须把 `MAX_CELLS` 上调到 **≥38**（`mapper_abi_v6_test` 的 `static_assert(MAX_CELLS==24)` 需随需求表更新），或找到「1 cell 多 chunk」的新机制（ABI 改动，更大）。

### 5.2 **GAP-M2 · `mmc5_bg_vpage` / `mmc5_spr_vpage` 指针表无 op**

- `mmc5.cpp:47-86` 直接写 `g_bus.mmc5_bg_vpage()[...]` / `mmc5_spr_vpage()[...]`，值是**预偏移指针** `&chr_ptr[0][V<<N] - A`，并按 `CHRmask1/2/4/8[0]` 掩码；PPU 渲染热路径用 `MMC5BGVRAMADR`/`MMC5SPRVRAMADR` 宏直读（`ppu.cpp:132`、`ppu_rendering.cpp:166`、`pputile_template.cpp:173`）。⇒ 现有 op 1..=23 均不表达（不是标准 CHR 窗口），需**新 op kind**（如 `SetupMmc5ChrPages`）或回到标准映射（不等价）。

### 5.3 **GAP-M3 · PPU 热路径的反向钩子面（最大缺口）**

- `FFCEUX_PPURead = mmc5_PPURead` / `FFCEUX_PPUWrite = mmc5_PPUWrite`（`mmc5.cpp:1095-1096`）：全局 PPU 读/写钩子（自定义取读，含 `split` / `ExRAM` / `MC5HackCHRMode` / `NTRefreshAddr` / `newppu_get_scanline` 等分支，`mmc5.cpp:162-300`）。
- `MMC5_hb(int scanline)` 不是注册钩子，而是 **`ppu_rendering.cpp` 硬编码调用**：`if (MMC5Hack) MMC5_hb(...)`（`:705/:1335/:1810/:2184` 四处，含渲染循环内）。
- 一组 `MMC5Hack*` 全局被 PPU 热路径直接读：`MMC5HackCHRMode` / `MMC5HackSPMode` / `MMC5HackSPScroll` / `MMC5HackSPPage` / `MMC5HackVROMPTR` / `MMC5HackVROMMask` / `MMC5HackExNTARAMPtr`（`ppu.cpp:152-159`、`ppu_rendering.cpp:463-493`、`pputile*.cpp`）。
- ⇒ 这是**引擎 ↔ 板级反向耦合**（PPU 渲染核心直接依赖 MMC5 语义），不是「加 op / 加事件」能表达的。要么改 `ppu.cpp` / `ppu_rendering.cpp` / `pputile_template.*` 把 MMC5 专用路径泛化为可插拔回调（跨模块大改，不再「不动不变式」），要么 mmc5 保持 C++ 薄壳/不迁。

### 5.4 其余可表达部分（若将来做引擎面扩张）

- `$5105` / `MMC5Synco` 的 4 个 NT 页 = `NTARAM` / `NTARAM+0x400` / `ExRAM` / `MMC5fill`：可用 op 10（源 = cell / NTARAM、offset 0/0x400、ram 1/1/1/0 —— 与 `PPUNTARAM` 位语义一致）；
- `FCEU_dwmemset(MMC5fill, ...)`（`:541/:547/:659/:662`）：Rust 自有 cell 内存内直接填（无需 op）；
- `FCEU_CheatAddRAM(1, 0x5c00, ExRAM)` = op 13（cell 源）；`MMC5WRAM` 的 `FCEU_CheatAddRAM(8, 0x6000, WRAM + ((V*8192)&(WRAMSIZE-1)))` = op 13（WRAM 源 + offset；P1-4 已补）；
- `setprg8r(0x10,...)` / `setprg8/16/32` / `setchr1/2/4/8` = op 2 / 1 / 3 / 4 / 5 / 17 / 6 / 7；
- 读/写 handler 4 写 + 3 读（`Mapper5_write` / `Mapper5_SW` / `MMC5_ExRAMWr` / `MMC5_WriteROMRAM`；`MMC5_read` / `MMC5_ExRAMRd` / `MMC5_ReadROMRAM`），其中 `MMC5_read` 返回 `mul` 乘/`MMC5IRQR`、`MMC5_ReadROMRAM` 读 `g_bus.page()`/`DB` —— C++ 薄壳读 Rust cells 可行（但依赖 `WRAMMaskEnable` / `MMC5MemIn` 判定）。
- `wsize` 由 `DetectMMC5WRAMSize(CRC32)` / iNES 2.0 决定（`mmc5.cpp:355-400` 附近）：C++ 桥算完填现有 `spec.wram_kb`，Rust 按此分配 WRAM ✓；`info->addSaveGameBuf`/`FCEU_MemoryRand`/`MMC5HackExNTARAMPtr=ExRAM` 等桥层接线可行。
- 音频：同 vrc6 的 GAP-V1/V2（`nesincsize` + 写后 `sfun` 刷新）+ `MMC5RunSound`/`MMC5RunSoundHQ`/`MMC5HiSync`/`Mapper5_ESI`。

### 5.5 mmc5 结论

**在当前 rev-6 + 现 op 表下不可表达**（GAP-M1/M2/M3 任一即阻断）⇒ 建议走 Q1 的**显式登记「不可迁」类**（证据即本节），或另立一项「引擎面扩张」专项（`MAX_CELLS≥38` + 新 op + PPU 反向钩子泛化）再谈迁移。

---

## 六、需要业主裁决的事项

| # | 事项 | 选项 | 建议 |
|---|---|---|---|
| **D1** | vrc6 音频时间基准 GAP-V1/V2 的处置 | A) 加性 ABI rev 7（新增只读时间基准入口/参数，显式推翻 P1-0「不再 rev 7」）· B) 薄壳：状态迁 Rust、合成留 C++（扩 Q2 例外，类比 VRC7）· C) 登记 vrc6 不迁 | **A**（最小面：一个只读入口；保住 Q2「Rust 拥有合成」与 vrc6a 音频锚的验证价值）；若不愿动 ABI 则 **B** |
| **D2** | mmc5（GAP-M1/M2/M3）处置 | A) 按 Q1 显式登记不迁（写入 CHANGELOG Known limitations 与本计划 §八）· B) 立「引擎面扩张」专项（MAX_CELLS≥38 + 新 op + PPU 反向钩子泛化） | **A**（当前不迁；将来若要迁另立项，不阻塞 P2/P3） |
| **D3** | P2 的 mapper 90 开工切分 | A) 立即开工，只迁 mapper 90（209/211/TEK90 留 legacy，需接受同文件静态共存/拆分成本）· B) 先补 209/211/TEK90 锚再整族迁（严格 Q4）· C) 等 D1/D2 一起定后再开工 | **A**（90 有锚且可表达；209/211 保持 legacy，不违反 Q4「无锚不得迁」） |

---

## 八、裁决回执：三项「最优解」选择（r15，业主授权「请你分析出一个最优解」）

### D1 → 选 **A：加性 ABI rev 7（音频时钟入口）+ 两处 adapter 语义修正（不改冻结签名）**

- **排除 B/C/D 的理由**：B（合成留 C++）违背 Q2「Rust 拥有芯片状态与合成」，且 vrc6a 音频锚无法验证 Rust 合成；C（不迁）会让 C2 整类失去唯一可验证样板（vrc7 走 OPLL 例外、mmc5 因 GAP-M1..M3 不迁、n106/69 同缺时间基准 ⇒ C2 整类给不出「可表达性结论」）；D（借 cell 传时钟）破坏「cells = ex-state 表」契约且 RChange 更新路径脏。A 只加 1 个只读入口、无布局变化，可把 C2 的可表达性结论做实。
- **具体面（P2 实施）**：
  1) **rev 7 加性新增 1 个入口** `fceux11_mapper_audio_set_clock(ctx, soundtsinc: u32, nesincsize: i32) -> i32`，由 `RustExpansionAudio` 在**每次 `fill()/hi_fill()` 调 Rust 前**以当前 `soundtsinc` / `nesincsize` 同步（⚠️ `SetSoundVariables` 先调 `FCEU11_ExpRegionChanged` 后算两个值（`sound.cpp:1749-1762`）⇒ 不能在 `region_changed()` 里取新值）；显式推翻 P1-0「不再出现 rev 7」（rev 6 的 7 个签名 / 2 个 kind / 全部布局逐字不变），`ABI_REVISION` 6→7 并同步三处旧版号断言（`mapper_abi_v6_test` / `mapper_reset_phase_test` / `mapper_p1_framework_test`）。
  2) **HQ 域修正（adapter 语义，不改签名）**：`hi_fill()` **必须传 `SOUNDTS`（WaveHi 的 cycle 域）**，不是 `engine_audio_end()`——P1-2 写「HQ 也传 end」是对 HQ 的误读：HQ 下 `do_sqv_hq` 的循环界是 `SOUNDTS`（`vrc6.cpp:233/237`），`hi_sync(ts=left)` 同为 cycle 域；LQ 侧 `fill()` 继续传 `end`（Rust 由 `out.len()` 得 `end`，并自行取 `end & 0xF` 残差复刻 legacy `cvbc=count` 行为）。
  3) **mid-frame 写即刷新的桥层实现（不改签名）**：音频板的写 handler 蹦床在转发 `fceux11_mapper_write` 并应用 plan 之后，按当前模式调用一次 adapter 的 fill/hi_fill（LQ 用当前 `end`，HQ 用当前 `SOUNDTS`），等价于 legacy `run_sfun`；「刷全部声道」与「只刷该声道」在寄存器未变时波形等价（累加器与相位状态持续），P2 用 `golden_wav/vrc6a`（LQ）与 `golden_wav_hq/vrc6a`（HQ）逐样本验证。

### D2 → 选 **A：mmc5（+ EKROM/ELROM/ETROM/EWROM）按 Q1 显式登记「不可迁」**

- 证据（P2 试点）= §五 GAP-M1/M2/M3；Q1 ① 满足；② 业主本轮授权「分析出最优解」视为确认；③ 写入本计划 §八 第 9 项与 `CHANGELOG.md [Unreleased] Known limitations`（本轮已落）。
- 成本/风险：M3 要改 `ppu.cpp` / `ppu_rendering.cpp` / `pputile_template.*` 的帧时热路径并引入回调/条件判断（bench tolerance 与像素逐字不变风险）；M1 要上调容量锁（`MAX_CELLS` 24→≥38）；M2 要新 op；且音频同缺 D1 时钟。收益仅 5/236 个注册条目。将来若要做另立「引擎面扩张」专项，不在 P2/P3 内做。

### D3 → 选 **A：立即只迁 mapper 90（209/211 留 legacy；TEK90 共享 `Mapper90_Init` 同一代码路径随 90 走 Rust，由 90 的锚覆盖并在 P2 测试补 TEK90 UNIF 冒烟）**

- 90 可表达（§三）+ 有锚（`golden_mapper/mapper90.bin` + byte-diff `mapper90`）；209/211 无锚 ⇒ Q4 不得迁；先补 209/211/TEK90 锚再整族会推迟 P2 的 C1 性能阻塞项验证。
- P2-1 开工清单：新 Rust 板 `boards/m90` + 桥 `mapper_90_rust.{h,cpp}` + `Mapper90_Init` 改蹦床（`Mapper209_Init` / `Mapper211_Init` 原样留 `90.cpp`）+ handler id ×9 写 / ×1 读 + tick / hook2 / ppu 全地址 / reset + 18 cells（NMS 大端）+ spec 传 chr 尺寸（`CHRmask1`）+ 锚门禁与变异体 + tick 性能实测（阻塞项 ≤ +2%）。

---

## 九、变更记录

| 轮次 | 日期 | 内容 |
|---|---|---|
| **r1** | **2026-12-27** | **P2-0 完成（S1 + S2）。**
| **r3** | **2026-12-27** | **P2 试点实施后回填**：① §三 NMS0..3 字节序更正（x64 LE 为小端，`RLSB` 只在大端构建翻转）；② D1/D2/D3 已按 §八 实施完成——P2 收口件见 `docs/plans/FCEUX11-mapper全量Rust迁移-P2-试点收口-2026-12-27.md`（90 与 vrc6 迁 Rust、rev 7 加性时钟、mmc5 登记不迁）。 |
| **r2** | **2026-12-27** | **D1/D2/D3 裁决回执（§八）**：D1 = A（加性 rev 7 单一时钟入口 + HQ `SOUNDTS` 域修正 + 写后 flush 桥层实现；排除 B/C/D 理由与 `sound.cpp:1749-1762` 顺序陷阱已记）· D2 = A（mmc5 按 Q1 登记不迁，已写计划 §八 第 9 项 + CHANGELOG Known limitations）· D3 = A（只迁 mapper 90，209/211 留 legacy，TEK90 同路径随 90 并补 UNIF 冒烟）。**未改产品源码。** | ① S1：本机 ninja `#deps 0` 根因 = CMake 4.3.1 中文 locale 下 `/showIncludes` 前缀被错解码（乱码写进 `CMake{C,CXX}Compiler.cmake` / `rules.ninja`）；修正为 `注意: 包含文件:  ` 并重配后实测 `#deps 58`（含 `mapper_rust_exec.h`）；给出新 build dir 自检/修正配方。② S2：三板逐项映射到现有面；**90 完全可表达**（op 1/3/4/5/6/7/8/10/11/12/17/21 + tick + hook2 + PPU 全地址 + 18 cells ≤24）；**vrc6 = 映射/IRQ/cells 可表达 + 音频 GAP-V1（`nesincsize`/`soundtsinc` 未暴露）与 GAP-V2（mid-frame 写即刷新）**；**mmc5 不可表达**（GAP-M1 cells 38>24 · GAP-M2 自定义 vpage 表无 op · GAP-M3 `FFCEUX_PPURead/Write` + `MMC5_hb` + `MMC5Hack*` 反向耦合）。③ 提出 D1/D2/D3 三项待裁决。**未改产品源码、未迁板。** |
