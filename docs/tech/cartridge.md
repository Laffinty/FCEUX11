# 卡带格式与 Mapper — 原理、FCEUX11 设计与经验知识

> **STATUS: ACTIVE**（知识库参考文档；最后核对 2026-12-08）
> 素材来源：NESdev Wiki（CC BY-SA，`nesdev.org/wiki/INES`、`NES_2.0`、`UNIF`、
> `MMC1`、`MMC3`、`UxROM`、`CNROM`、`AxROM`、`CPROM`、`PPU_rendering`）+ FCEUX11 源码。
> **2026-12-08 增补**：§1.5 四个 latch 家族的规格要点（bus conflict 的 submapper
> 语义、逐板窗口/CHR 粒度/镜像位）、§2.5 与本仓实现的逐条对照（含 4 处偏差 D1–D4）、
> §3.1 NESdev 页面快照出处表（**不必再重新下载**）。

---

## 一、硬件原理（Wiki 综合）

### 1.1 卡带的本质

NES 主板上没有 ROM——所有程序与图形数据都在卡带上，卡带同时决定**地址映射**
（PRG/CHR bank）、**镜像模式**（nametable 布线）、**扩展 RAM/音源**。CPU 总线上
$6000-$FFFF、PPU 总线上 $0000-$1FFF 的行为完全由 mapper 芯片决定。

- **PRG**：程序 ROM，8/16/32KB 换页；最后 16KB 通常固定在 $C000。
- **CHR**：图案 ROM/RAM，4/8KB 为基本页粒度。
- **WRAM**：$6000-$7FFF，常带电池。
- **Nametable mirroring**：水平/垂直/单屏/四屏，由卡带布线或 mapper 寄存器动态控制
  （MMC1 是后者的代表）。

### 1.2 MMC3 的 IRQ（精度要点）

- 计数器由 **PPU A12 上升沿**驱动（CHR pattern 取址 $0000/$1000 空间切换的边沿），
  不是「每 scanline」——同一行内 sprite fetch 即可触发多次。
- $C000 latch / $C001 reload / $E000 disable / $E001 enable；count 减到 0 或 reload
  时重装并在下一次 A12 边沿触发 IRQ。
- 常见游戏兼容 hack：在 A12 边沿前需要「fetch 一轮背景 pattern」做滤波（硬件在
  A12 拉高前有取址序列）；不同游戏对触发行的选择敏感。

### 1.3 MMC1 的串行写入

- 5 次写移位组装一个 5bit 命令；写 bit7=1 复位整个移位链到「接收第 0 位」状态。
- 寄存器 0：镜像 + CHR 模式 + PRG 模式低 2 位；寄存器 3：PRG bank，$C000 固定
  最后 bank 的模式下 $8000 可换页。

### 1.4 iNES / NES 2.0 / UNIF（Wiki `INES`、`NES_2.0`、`UNIF`）

- iNES 头 16 字节：magic `NES\x1A`、PRG/CHR 大小、flags 6-15。flags6: mirroring
  （bit0，1=垂直）、battery、trainer、四屏（bit3，压倒 bit0）、VS/PlayChoice 位；
  flags7: NES 2.0 识别（bit2-3 = 0x08）。
- **NES 2.0** 扩展：mapper 高位 + submapper（byte 7/8 高 4 位）、PRG/CHR RAM shift
  计数字节、TV system（byte 12）、VS 参数（byte 13）、扩展设备（byte 15）。
- **UNIF**：块结构替代 iNES，板名直接对应布线（`NES-xxx`/`UNL-xxx` 前缀）。
- 现实中的 ROM 头普遍不可靠：垃圾头清洗 + 按 MD5/CRC 的数据库修正（如
  `ines-correct.h`）是模拟器必备工序。

### 1.5 四个 latch 家族的 NESdev 规格要点（UxROM / CNROM / AxROM / CPROM）

> 来源：NESdev Wiki `UxROM`(oldid 24147) / `CNROM`(24774) / `AxROM`(24152) /
> `CPROM`(1200)，2026-12-08 取得，版本号见 §3 出处表。Wiki 内容按 CC BY-SA 引用。

#### 1.5.1 bus conflict 的 submapper 语义（三个页面一致）

| submapper | 语义 |
|---|---|
| **0** | 冲突行为**未知**（UxROM / AxROM 明确写"模拟器**不应**模拟冲突"） |
| **1** | **无** bus conflict |
| **2** | **AND 型** bus conflict：写入值与**被写地址处的 PRG-ROM 内容**按位与 |

⇒ iNES 2.0 头下 `submapper == 2` 是"要模拟 AND 型冲突"的**唯一**信号；
iNES 1.0 没有 submapper ⇒ 按 0/1 语义 ⇒ **不模拟**。
⇒ ⚠️ 与"老模拟器默认总开冲突"的做法不同（UxROM 页点名 FCEUX 传统默认开冲突）：
**本仓按 submapper 分，是比 FCEUX 传统默认更贴合 NES 2.0 语义的做法**。

#### 1.5.2 逐板要点

| 板 | mapper | PRG 窗口 | CHR | PRG RAM | 镜像 | 冲突 |
|---|---|---|---|---|---|---|
| **UxROM**（UNROM/UOROM） | 2 | `$8000-$BFFF` 16K 可切；`$C000-$FFFF` **固定末 bank** | 8K CHR-RAM，不换页 | 无 | 固定 H/V（焊盘） | 按 submapper |
| **CNROM** | 3 | 32K 不换页 | 8K 窗口，32K CHR-ROM（最多 4 bank） | 规范：**仅 Hayauchi Super Igo** 有 2 KiB，且**镜像三次** | 固定 H/V（焊盘） | 按 submapper |
| **AxROM** | 7 | `$8000-$FFFF` **整段 32K 可切** | 8K CHR-RAM，不换页 | 无 | **single-screen，由 mapper 选 A/B** | 按 submapper（实际只有 AMROM/AOROM 有冲突） |
| **CPROM** | 13 | 32K 不换页 | **4K** CHR-RAM 四 bank：`$0000` 固定首 4K，`$1000` 可切 4K | 无 | 固定 Vertical | **恒有** |

#### 1.5.3 关键寄存器位

- **UxROM**：bit0-2 选 16K bank（UOROM 用 bit0-3）。
- **AxROM**：bit0-2 选 32K bank；**bit4 选 1KB VRAM 页**（决定 single-screen A/B）。
- **CNROM**：bit0-1 选 8K CHR bank（普通 mapper 3）；oversize 版用 bit0-3（最多 128K）；
  mapper 185 用另外两个位做 CHR-ROM 的 CS1/CS2 使能（选错值 ⇒ 图案表读开线）。
- **CPROM**：bit0-1 选 4K CHR RAM bank。

#### 1.5.4 UNIF 的两个 chunk 与 iNES 不等价

- **`MIRR`**：0=水平 1=垂直 2=one-screen A 3=one-screen B 4=四屏 **5=mapper 选**
  ⇒ AxROM 走 UNIF 时填 5，与 iNES 2.0 下由 mapper 决定 single-screen 是同一件事。
- **`BATR`**：电池 RAM 标志 ⇒ UNIF/iNES 1.0 的"是否电池"走 `info->battery`
  （iNES flags6 bit1 同义）；**iNES 2.0 走的是 `info->battery_wram_size`**
  （byte10 高半字节的 PRG-NVRAM shift 计数）。
  ⇒ ⚠️ **这两个字段不是一回事**，iNES 2.0 的路径**不能用**头字节 6 的电池位代替。
- **UNIF 已被官方标为 deprecated**（2008 年作者弃用 ⇒ 由 NES 2.0 取代）⇒
  给 UNIF 补测试的优先级低于 iNES 2.0。

---

## 二、FCEUX11 具体设计

### 2.1 加载流程

**iNES**：`iNESLoad`（`src/ines.cpp:54-91`，薄封装）→ Rust `fceux11-formats`
（`src/rust/crates/fceux11-formats/src/ines.rs`：magic 校验、垃圾头清洗、NES 2.0
识别 :548-562）→ `iNESLoadCore`（`src/ines_load.cpp:142-271`：PRG/CHR 分配 0xFF
填充、trainer 512B、NES 2.0 WRAM/VRAM/submapper、MD5 数据库修正、默认手柄按 CRC
查询、四屏 ExtraNTARAM、`SetupCartMirroring`）→ `iNES_Init`（`src/ines_init.cpp`，
查 `ines_bmap.h` 的 `bmap[]`）→ `create_cart_for_mapper`（`src/cart_class.cpp:47-59`）。

**UNIF**：`UNIFLoadCore`（`src/unif_load.cpp:103-185`），板名剥前缀后查
`unif_bmap.h`，PRG/CHR 向上取 2 的幂（最小 2KB/8KB）。

**NES 2.0 支持度**（`ines.rs:548-648`）：submapper、WRAM/VRAM/battery shift 换算、
TV system（NTSC/PAL）、VS PPU 类型、扩展设备→默认手柄。未使用 misc ROMs 等字段。

### 2.2 Mapper 注册（双轨制）

1. **传统表**：`src/ines_bmap.h` 的 `BMAPPINGLocal bmap[]`，269 项，覆盖 mapper 0-255
   及若干 >255 号；mapper 20（FDS）被注释掉，走 `fds.cpp`。非 2 的幂 ROM 白名单
   `{53,198,228,547}`（`ines_bmap.h:16-19`）。
2. **C++ 静态注册表**：`src/boards/registry.h:48-78` 的 `MapperEntry{mapper_number,
   name, legacy_init, factory}` + `MapperEntryRegister` 常量构造（如 vrc6.cpp 注册
   24/26、mmc1.cpp 注册 1/105、mmc3.cpp 注册 4/12/37/44…）。未注册 mapper 返回
   nullptr 走旧函数指针路径。**注意 MSVC /OPT:REF 死代码消除陷阱**（registry.h:67-76）。

新 mapper 的接线模式：Init/Power 里 `SetWriteHandler/SetReadHandler` 挂地址钩子 +
`setprg8/16/32`、`setchr1/2/4/8`（`src/cart.h:28,156`；带 RAM 区号的
`setprg8r/setchr1r` 在 `cart.cpp:178-227`）+ `setmirror/SetupCartMirroring`。
写 WRAM 由 `prg_is_ram[]` 门控（`CartBW`，`cart.cpp:96-126`）。

### 2.3 代表 mapper 实现

- **MMC3（mapper 4，`src/boards/mmc3.cpp`）**：$8000/$8001 命令+数据（R 槽缓冲
  DRegBuf 延迟应用）；IRQ 计数器由 **PPU 渲染循环的 `GameHBIRQHook`** 时钟——
  新 PPU 在 sprite fetch `s==2` 处（`ppu_rendering.cpp:2060-2074`，条件用 pattern
  使能位而非 sprite 使能位：Dragon's Lair），旧 PPU 在 DoLine 中段（:772-792）。
  变体 hack：KickMaster（scanline 238 双时钟）、PAL Star Wars（240）。
- **MMC1（mapper 1，`src/boards/mmc1.cpp:128-160`）**：5 次写移位，bit7 复位；
  DRegs[0-3] = mirror/CHR/CHR+PRG/PRG；mode3 下 $8000 换页、$C000 固定 $0F。
- **UxROM（mapper 2，`src/boards/datalatch.cpp`）**：`setprg16(0xC000, ~0)` 固定
  末 bank，$8000-$FFFF 任意写锁存 $8000 bank；同文件容纳 CNROM/AOROM 变体。
  **bus conflict 是条件模拟的**：iNES 2.0 头且 `submapper == 2` 才模拟 AND 型冲突
  （`datalatch.cpp:164`），iNES 1.0 头不模拟（见 §1.5.1）。

### 2.4 扩展音频

VRC6/VRC7/FDS/N163/5B 等 mapper 音源经 `ExpansionAudio` 基类（`src/expansion_audio.h`）
挂入 APU 的 `FlushEmulateSound`，见 [apu.md](apu.md) §2.4。

### 2.5 四个 latch 板：本仓实现 vs NESdev 规格（2026-12-08 逐条核对）

坐标：`src/boards/datalatch.cpp`（`UNROMSync:150` / `CNROMSync:169` /
`ANROMSync:181` / `CPROMSync:225`；`Latch_Init:68`；`LatchWrite:37`）。

| # | NESdev 规格 | 本仓实现 | 判定 |
|---|---|---|---|
| 1 | UxROM：`$8000-$BFFF` 可切 16K、`$C000-$FFFF` 固定末 bank | `setprg16(0x8000, latche)` + `setprg16(0xC000, ~0)` | ✅ 一致 |
| 2 | submapper 2 = AND 型冲突（UxROM/CNROM/AxROM） | `bus_conflict = ines2 && submapper==2`（`:164`、`:176`） | ✅ 一致 |
| 3 | 冲突 = 写入值 & **被写地址处的 PRG-ROM 内容** | `latche = V & CartBR(A)`（`:40`） | ✅ 一致 |
| 4 | AxROM：`$8000-$FFFF` 整段 32K 可切 | `setprg32(0x8000, latche & 0xF)`（`:182`） | ✅ 一致 |
| 5 | AxROM：寄存器 bit4 选 single-screen A/B | `setmirror(MI_0 + ((latche>>4)&1))`（`:183`） | ✅ 一致 |
| 6 | CPROM：4K CHR RAM 四 bank，`$0000` 固定首 4K | `setchr4(0x0000,0)` + `setchr4(0x1000, latche&3)`（`:226-227`） | ✅ 一致 |
| 7 | CPROM：CHR 容量 16 KiB RAM（两个 8 KiB） | 同上（8K 粒度选页 ⇒ 覆盖 16 KiB） | ✅ 一致 |
| **D1** | CNROM：PRG-RAM **仅 Hayauchi Super Igo** 有 2 KiB，且**镜像三次** | 恒给 **8 KiB 线性** WRAM（`:81-126`） | ⚠️ **偏差**（legacy 有意：Hayauchi 兼容；代价是 `$6800` 以后不再镜像） |
| **D2** | AxROM：PRG RAM **None** | legacy 恒给 8 KiB（`:193` 的 `wram=1`） | ⚠️ **偏差**（legacy 有意：blargg `$6000` 结果协议需要 RAM 窗口） |
| **D3** | AxROM：submapper 2 = AND 型冲突 | `busc = 0`（`:193`）⇒ 恒不模拟 | ⚠️ **偏差**（ANROM 实体板确无冲突，但 AMROM/AOROM 有） |
| **D4** | CPROM：**恒有** bus conflict | `busc = 0`（`:232`）⇒ 恒不模拟 | ⚠️ **偏差** |

⇒ **7 处一致 + 4 处偏差（D1–D4）**。
⇒ **偏差一律不改**：本仓的迁移口径是 **parity-first（与 legacy 逐字节一致）**，
"按规范修正"是**另立专项**的事（会改行为 ⇒ 要重跑期望值评审）。
⇒ 偏差登记在
`docs/history/plans/FCEUX11-datalatch族-Rust全量移植-构建计划-2026-12-08.md` §8.7。

---

## 三、经验与魔数（开发者备忘）

| 事实/魔数 | 出处 |
|---|---|
| `bmap[]` 269 项是 mapper 号→init 的唯一权威表；注册表只覆盖 C++ 化的子集 | ines_bmap.h / boards/registry.h |
| mapper 号 >255 的（256/258/259/268/406/547…）是 FCEUX 自有扩展号，非 iNES 标准 | ines_bmap.h |
| MMC3 A12 hook 的判定条件 `s==2`（sprite fetch 的第 2 次取址）是经验值 | ppu_rendering.cpp:2060-2074 |
| 非 2 的幂 ROM 白名单 mapper {53,198,228,547} | ines_bmap.h:16-19 |
| 0xFF 填充 PRG/CHR 再 memcpy | 头尺寸与实际 ROM 不符时的容错（ines_load.cpp:182-202） |
| 垃圾头清洗在 Rust 侧做，C++ 侧不做二次清洗 | ines.rs:502 起 |
| `PPU 侧 mirroring 修改前必须 notify_line_update()` | ppu_class.cpp:157-163 |
| savestate：mapper 状态与 PRG/CHR 页表都要进 chunk；新 mapper 忘记导出状态是常见 bug | 见各 board 的 MapperStateBlock |
| **`Latch_Init` 的四条分支判的是四个不同字段**：非 iNES2 的电池分支用 `info->battery`（iNES flags6 bit1 / UNIF `BATR`），iNES2 的用 `info->battery_wram_size`（byte10 高半字节的 PRG-NVRAM shift）；两者**不可互换** | datalatch.cpp:111-114 vs :122-124 |
| **非 iNES2 路径的 `$6000-$7FFF` 不是卡带 WRAM**：legacy 只在 iNES2 分支发 `setprg8r(0x10,0x6000,0)`，`SetupCartPRGMapping` 只注册 chip 不装窗口 ⇒ 未映射页由 `Bus::reset_mapping` 指向 `nothing` 相邻静态区 | bus.cpp:320-331 / bus.cpp:545-573 / datalatch.cpp:104-128 |
| **NES 2.0 头的字段映射**：byte9 = PRG-ROM 高位尺寸（**不是** PRG-RAM 尺寸！）、byte10 = PRG-(NV)RAM、byte11 = CHR-(NV)RAM；移位公式 `64 << shift`，指数-乘数 `2^E*(MM*2+1)` 字节 | NESdev《NES 2.0》页 oldid 24719 |

### 3.1 NESdev 页面快照出处（**不用再重新下载**）

本地快照目录：`C:\Users\ikrx2\Desktop\新建文件夹\`（**仓库外**，仓库只留本库蒸馏后的 md）。
每份快照是 `<页面名> - NESdev Wiki.html` + 同名 `_files` 目录（CSS/图片）。
**要重新取某页时**：从 `https://www.nesdev.org/wiki/<页面名>` 用浏览器"另存为 → 网页，仅 HTML"。

| 页面 | Wiki oldid | 最后编辑 | 本地文件 |
|---|---|---|---|
| UxROM（含 UNROM 家族） | 24147 | 2026-08-26 | `UxROM - NESdev Wiki.html` |
| CNROM | 24774 | 2026-12-08 | `CNROM - NESdev Wiki.html` |
| AxROM | 24152 | 2026-08-27 | `AxROM - NESdev Wiki.html` |
| CPROM | 1200 | 2016-06-09 | `CPROM - NESdev Wiki.html` |
| UNIF | 23877 | 2026-06-05 | `UNIF - NESdev Wiki.html` |
| MMC1 | 24550 | 2026-10-28 | `MMC1 - NESdev Wiki.html` |
| MMC3 | 24445 | 2026-10-14 | `MMC3 - NESdev Wiki.html` |
| NROM | 23660 | 2026-03-15 | `NROM - NESdev Wiki.html` |
| NES 2.0 | 24719 | 2026-11-29 | `NES 2.0 - NESdev Wiki.html` |
| iNES | 23194 | 2025-10-27 | `iNES - NESdev Wiki.html` |
| Mapper 总表 | 24625 | 2026-11-05 | `Mapper - NESdev Wiki.html` |

⚠️ **`Mapper - NESdev Wiki.html` 只是 mapper 号索引（000…255 链接表），不含特性表**
⇒ 要查某块板的规格，**必须下该板自己的页面**（如 UNROM 归在 `UxROM` 页）。

## 四、相关文档

- MMC3 IRQ 与 PPU 的耦合细节：[ppu.md](ppu.md) §2.4
- mapper 号清单与板文件对照：`src/ines_bmap.h`（权威）
- 测试治理（MMC3 18 条 ROM）：[F11QA.md](F11QA.md)
- datalatch 族（mapper 2/3/7/13）迁移到 Rust 的计划与 parity 基线：
  `docs/history/plans/FCEUX11-datalatch族-Rust全量移植-构建计划-2026-12-08.md`
  （冻结指纹 `tests/fixtures/golden_mapper_latch_fingerprint.json`；
  D1–D4 四处偏差的登记在 §8.7）
