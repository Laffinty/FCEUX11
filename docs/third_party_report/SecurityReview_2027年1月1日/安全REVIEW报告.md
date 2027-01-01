# FCEUX11 安全 REVIEW 报告（穷尽版）

| 项 | 内容 |
|---|---|
| **对象** | `D:\Desktop\FCEUX11-main`（全量快照，2,124 文件 / ≈34.7 MB） |
| **项目** | FCEUX11 v2.1.5 — FCEUX 衍生的 Windows NES/Famicom 模拟器（Qt6 + Rust），含实验性 GBA 支持 |
| **方法** | 纯静态分析（未编译、未运行、未安装依赖、未修改任何产品文件）；6 条并行审计线 + 根代理交叉切面核查；辅以公开 CVE / 漏洞库对照 |
| **日期** | 2027-01-01 |
| **配套件** | 本报告 + 6 份分线详查报告（`SecurityReview/findings/A~F_*.md`，约 30 万字节证据链） |

---

## 0. 执行摘要

### 0.1 三句话结论

1. **没有暗藏恶意代码。** 本快照 2,124 个文件与公开上游 `Laffinty/FCEUX11@2e24cb15c77b` 的 Git blob **逐一 SHA-1 一致（差异 0、缺失 0、多余 0）**；全仓无 PE/ELF 伪装体、无夹带载荷、无键盘记录/凭据窃取/远程回连/隐藏持久化/混淆解码执行链。
2. **但存在 3 条真实可利用的内存破坏缺陷（High）**，其中 2 条是“打开一个文件即触发”，1 条是“打开一个压缩包即触发”。
3. **另有 21 条 Medium**（含 4 条供应链/CI、4 条配置与沙箱、5 条解析器 DoS、4 条 FFI/跨语言契约）与 **18 条 Low/Info**。

### 0.2 发现总览

| 级别 | 条数 | 是否有“打开文件即触发”的路径 |
|---|---|---|
| Critical | 0 | — |
| **High** | **3** | **3 条全部是**（IPS 旁置文件 / AVI 文件 / ZIP 成员名） |
| **Medium** | **21** | 其中 8 条是 |
| Low | 12 | 部分 |
| Info | 6 | — |

### 0.3 三条 High（均已由我独立复核代码确认）

| ID | 缺陷 | 位置 | 触发条件 |
|---|---|---|---|
| **S-01** | IPS 补丁零长度 RLE 记录 → **65,536 字节堆越界写**（对应 **CVE-2026-142492**，本仓未回合上游修复） | `src/file.cpp:104-130` | 打开 ROM 时**自动**应用同目录 `<rom>.ips` |
| **S-02** | AVI RIFF 嵌套 LIST → `char indent[256]` 被 `memset(indent,' ',lvl*3)` **栈溢出**（≥86 层） | `src/drivers/Qt/avi/gwavi.cpp:816-825` | 打开恶意 `.avi` |
| **S-03** | `getFileBaseName()` **无长度上限**写入调用方 512B 栈缓冲 → **栈溢出** | `src/drivers/Qt/ConsoleUtilities.cpp:136-140` ← `fceu_archive.cpp:387` | 打开含超长成员名的 ZIP |

---

## 1. 审计方法与完整性基线

### 1.1 完整性基线（本次审计的基石）

```
上游 tree blobs : 2124   (GitHub API, commit 2e24cb15c77b, 2026-12-30)
本地逐文件 git blob SHA-1 比对：
    matched = 2124    mismatch = 0    missing = 0    extra = 0
```
**含义**：本快照**不含任何相对上游的植入或二次改写**。因此本次审计的定位从“找后门”转为“判定上游代码本身的安全质量”，这也让所有结论都可通过上游仓库独立复核。

### 1.2 六条并行审计线（全部完成）

| 线 | 覆盖 | 详查报告 | 条数 |
|---|---|---|---|
| A 构建/CI/供应链 | CMake×4、3 个 workflow、scripts(148)、tools(16)、vcpkg/Cargo/build.rs、归档服务器、发布链 | `findings/A_supplychain.md` | 22 |
| B C++ 核心 | iNES/UNIF/FDS/NSF/GBA 装载器、savestate、movie、cheat、config、minizip、memory、crash_handler、netplay | `findings/B_cpp_core.md` | 12+ |
| C Qt/驱动/归档/媒体 | `drivers/Qt`(162)、`drivers/common`(28)、AVI/RIFF、TAS Editor(46)、输入后端、诊断/日志 | `findings/C_qt_drivers.md` | 14 |
| D Rust/FFI | formats/core/mapper/media/debug/utils 共 173 crate、2,318 处 `unsafe`、379 个 extern 导出、C ABI 契约 | `findings/D_rust_parsers_ffi.md` | 14 |
| E GBA/Lua | gba-core、src/gba/**、fceux11-lua 全 crate、Lua 加载链、f11qa 测试基础设施 | `findings/E_gba_lua.md` | 14+20 已核查 |
| F 资产/载荷 | 全部 2,124 文件魔数与熵、3 个 tarball、48+16 个 Lua、12 语言页、956 篇文档注入扫描 | `findings/F_artifacts.md` | 8 |

### 1.3 根代理交叉切面核查（分线未覆盖或需独立复核的部分）

| 核查项 | 结论 |
|---|---|
| Rust 依赖已知漏洞（GitHub Advisory 逐 crate 查询） | **锁定版本均不受影响**：zerocopy 0.8.59（advisory <0.2.9）、time 0.3.55（<0.3.47）、chrono 0.4.45（<0.4.20）、hashbrown 0.12.3/0.17.1（0.15.0–0.15.1）、base64 0.23.1（<0.5.2）、smallvec 1.15.2（<0.6.14）。**无 git 依赖、无 path 外部依赖、无 TLS 栈** |
| Cargo.lock 完整性 | 173 个包全部 `registry+crates.io`，全部带 checksum |
| `vcpkg.json` 依赖固定 | qtbase/qttools 6.8.0、sdl2 2.30.5、fmt 10.2.1 显式 override；`builtin-baseline` 固定提交 |
| 公开 CVE 复现性核对 | CVE-2026-136918 / 136919 / 2024-32258 逐条在本地代码验证（见 §6） |
| “文件可控长度被当作写入尺寸”**缺陷类全仓扫描** | 命中 30+ 处，逐一判定 → 产出 S-01、S-04、S-05 |
| 环境变量行为开关枚举（`getenv`/`env::var` 全量 68 处） | 全部为诊断/测试探针，**不可由不可信文件触发**；但 `FCEUX11_CRASH_DIR`/`GBA_PROBE_OUT`/`FCEUX11_A4_WAVEDUMP` 可让进程在任意目录写文件（Info，见 S-34） |
| 配置键语义悬案（分线标记“待验证”） | **已解决**：`Config::addOption(longArg, name, default)` 中 `longArg` 是命令行长参数（`loadlua`），**磁盘键名为内部名 `SDL.LuaScript`**（`configSys.cpp:719-723` 按内部名查表、`:780-785` 按内部名写盘）⇒ S-10 前提成立 |
| 归档成员名 → 落盘路径的语义 | `FileBase` 只取 **basename**（`splitpath`），写侧路径（`.srm/.cht/.fcs/.fm2`）用 `odirs[]`/`BaseDirectory` ⇒ **写侧无路径穿越**；仅 `.ips` 读取路径保留目录部分（S-21） |
| 后门专项（产品代码） | 无 `std::net`、无 `Command::new`（除构建/测试）、无隐藏写盘、无硬编码远端地址/密钥 |

### 1.4 本次审计的限制（据实说明）

- **纯静态**：未编译、未运行、未做动态验证；所有“可利用性”结论来自代码路径与数据流推演。
- **无 `.git` 元数据**：无法做提交历史/作者维度取证，只能做文件级比对。
- **Rust 侧未穷尽**：2,318 处 `unsafe` 中，本次覆盖了 FFI 边界、解析器入口与高危模式（`from_raw_parts` 115 处全查、`transmute` 1 处全查、`set_len` 0、`get_unchecked` 0），但未逐行审计 mapper 27 个板文件的全部索引算术。
- **未覆盖**：Qt 事件循环与 SDL 运行时行为、GPU 着色器路径、FDS/NSF 的音频子格式穷举、Unicode/编码边界（GBK/Big5 路径）。
- **CI/发布链结论依赖静态阅读**：未在真实 GitHub Actions 上复现。

---

## 2. 攻击面矩阵

```
                      ┌──────────────── 打开任意文件 ────────────────┐
用户双击文件 ────────►│ FCEU_fopen (file.cpp:267)                     │
                      │  ├─ ① libarchive_ScanArchive（format_all +   │
                      │  │     filter_all！）——对**每一个**被打开的文件│
                      │  │     都尝试解析为任意格式归档                │
                      │  ├─ ② minizip_ScanArchive（fallback）        │
                      │  ├─ ③ gzip 魔数探测 → 整包读入               │
                      │  ├─ ④ TryUnzip → uncompressed_size 截断      │
                      │  └─ ⑤ applyips：自动应用 <rom>.ips  ★S-01    │
                      └──────────────────────────────────────────────┘
                                        │
        ┌───────────────────────────────┼────────────────────────────────┐
        ▼                               ▼                                ▼
  格式装载器链                 旁置/同目录文件                     归档成员
 (fceu.cpp:499-522)            · <rom>.ips      ★S-01           · 成员名→栈缓冲 ★S-03
  iNES→NSF→UNIF→FDS→GBA        · fceux.cfg      ★S-10           · 成员名未NUL结尾 ★S-05
  (失败才前进)                  · disksys.rom                   · 成员数/尺寸无上限 S-06
                                                            · 归档内 <rom>.ips 路径穿越 S-21
        │
        ├─ 存档/录像：.fcs（chunk6 路径 ★S-04）· .fm2（Rust 解析，NUL panic S-07）
        │            .fcm（★S-08）· .fm3/.cht/.pal
        ├─ 媒体：.avi（RIFF 嵌套 ★S-02；短 chunk ★S-09）
        ├─ 脚本：.lua（无沙箱 S-11；配置文件自动执行 S-10）
        └─ GBA：.gba（存档反序列化长度不校验 S-12）
```

---

## 3. High 级发现（3 条，全部经独立复核）

### S-01 · IPS 补丁零长度 RLE 记录 → 65,536 字节堆越界写

**位置**：`src/file.cpp:70-154`（缺陷在 `:104-130`）｜**自动应用点**：`src/file.cpp:392-396`｜**文件名构造**：`src/file.cpp:156-160`
**对应公开漏洞**：**CVE-2026-142492**（FCEUX ≤ 2.8.0 `ApplyIPS()` 堆溢出，CVSS 4.0 = 8.5；上游修复 PR #863 / 提交 `245b4190453a47e76814227facba320531cf0c51`）

**缺陷代码（原文）**
```c
size=fgetc(ips)<<8;
size|=fgetc(ips);
if(!size)            /* RLE */
{
    ...
    size=fgetc(ips)<<8;      // ← 攻击者可控的 RLE 运行长度，取 0
    size|=fgetc(ips);
    if((offset+size)>static_cast<uint32>(fp->size))   // size==0 ⇒ 恒假 ⇒ 缓冲区不扩容
    { ...FCEU_realloc... }
    b=fgetc(ips);
    start=buf+offset;
    do
    {
        *start=b;      // ← 越界写
        start++;
    } while(--size);    // ← size==0 时 --size 下溢为 0xFFFF ⇒ 再写 65,535 次
}
```

**根因**：`do{...}while(--size)` 是**先写后判**；`uint16_t size` 为 0 时首次自减下溢为 `0xFFFF`，循环共写出 **65,536 字节**；而扩容守卫在 `size==0` 时不成立 ⇒ **堆缓冲区未被扩容** ⇒ 越界写。

**可利用前提（无需任何用户选项）**
1. 受害者获得含 `.nes` 的目录；
2. 同目录存在 `<rom>.ips`（`FCEU_MakeIpsFilename()` = 目录 + 基名 + 原扩展名 + `.ips`）；
3. 受害者双击打开该 ROM ⇒ `FCEU_fopen()` 走 `applyips:` 分支**自动**打开并应用它。

**最小触发输入（结构）**：`"PATCH"` + 3 字节 offset（≤ 目标文件长度）+ `00 00`（RLE 标记）+ `00 00`（RLE 长度=0）+ 1 字节填充值 = 11 字节。

**影响**：堆元数据/相邻堆块越界写（offset 可控、填充值 1 字节可控）⇒ 进程崩溃，理论可达任意代码执行。CVSS 3.1 ≈ 7.8（AV:L/AC:L/PR:N/UI:R/S:U/C:H/I:H/A:H）。

**独立复核与更正**（相对初判的修正）：① `FCEU_realloc` 失败即 `abort`（`src/utils/memory.cpp:122-135`），故“realloc 未判空导致空指针写”**不成立**；② `offset`(24 bit) + `size`(16 bit) 之和**不会溢出 uint32**；③ `fp->size` 上限约 16.8 MB，**不存在无限增长**；④ `fgetc` 返回 EOF 只致内容篡改（另列 S-13 Medium）。

**修复（与上游一致，最小改动）**
```c
// A run length of 0 underflows the uint16 size counter in a
// do/while(--size) loop and writes 65536 bytes out of bounds.
while(size--)
{
    *start=b;
    start++;
}
```
**并建议**：① `offset+size` 用 `uint64_t` 比较；② `fgetc` 返回 EOF 时立即失败退出；③ 给「自动应用旁置 IPS」加用户可见开关与提示（当前是静默行为）；④ 新增回归测试（构造零长度 RLE 的 `.ips`，断言不崩且 ROM 未被越界改写）。

---

### S-02 · AVI RIFF 嵌套 LIST → 栈缓冲溢出

**位置**：`src/drivers/Qt/avi/gwavi.cpp:816-825`｜**递归点**：同文件 `:870` `ret = readList(lvl+1);`

```c
unsigned int gwavi_t::readList(int lvl)
{
    ...
    char indent[256];
    memset( indent, ' ', lvl*3);   // ← lvl 为嵌套深度，攻击者完全可控
    indent[lvl*3] = 0;             // ← 同一越界
```
**根因**：AVI 的 LIST chunk 可任意嵌套，`lvl` 随嵌套深度线性增长；`lvl*3 ≥ 256`（即 **lvl ≥ 86**）时 `memset` 与下标赋值同时写出 `indent[256]` 之外 ⇒ **栈缓冲区溢出**。经典 AVI 嵌套 LIST 深度轻易超过 86。

**可利用前提**：用户打开恶意 `.avi`（“Open AVI”/Riff Viewer 路径）。
**影响**：栈溢出 ⇒ 崩溃；取决于栈布局，可能覆盖返回地址 ⇒ 代码执行。
**修复**：`indent` 在 `readList` 中**只用于调试缩进且实际未被使用**（死代码）——**直接删除该变量与两行赋值即可根治**；若保留则改为 `char indent[64]; if (lvl*3 < (int)sizeof(indent)) {...}` 并对 `lvl` 设上限。

---

### S-03 · `getFileBaseName()` 无长度上限写入 512B 栈缓冲 → 栈溢出

**位置**：`src/drivers/Qt/ConsoleUtilities.cpp:136-140`（缺陷）｜**调用点**：`src/drivers/Qt/fceu_archive.cpp:387-389`（及 20 处其他调用点）

```c
// ConsoleUtilities.cpp
j=0;
while ( filepath[i] != 0 )
{
    base[j] = filepath[i]; i++; j++;   // ← 无任何长度上限
}
base[j] = 0;
```
```c
// fceu_archive.cpp:387
char base[512], suffix[128];
getFileBaseName( asr.files[i].name.c_str(), base, suffix );   // ← 成员名长度不受限
```
**根因**：归档成员名来自 `libarchive` 的 `archive_entry_pathname()`，**长度不受限**（`item.name` 是 `std::string`）；`getFileBaseName()` 无边界拷贝进 512B 栈数组 ⇒ 成员名 basename 超过 511 字节即**栈溢出**。

**可利用前提**：用户打开含超长成员名的 ZIP（libarchive 为默认后端，`-D_USE_LIBARCHIVE` 恒开且**优先于** minizip，见 `fceu_archive.cpp:161-175`）⇒ **打开压缩包即触发**。
**影响**：栈溢出 ⇒ 崩溃/潜在代码执行。
**修复**：`getFileBaseName` 增加 `base` 容量参数并做截断（或改用 `std::string` 返回）；全部调用点同步。

---

## 4. Medium 级发现（21 条）

### 4.1 解析器与内存安全（8 条）

| ID | 标题 | 位置 | 级别依据 |
|---|---|---|---|
| **S-04** | savestate **chunk-6 路径未做 `sformat_validate` 前置校验** ⇒ `ReadStateChunkFromBuffer()` 中 `int pos += uint32 tsize` 有符号溢出为负 ⇒ 下一轮 `memcpy(toa, data+pos, 4)` 越界读 | `src/state.cpp:256-293`（缺陷）、`:636-638`（唯一绕过校验的分支）、`:599-602`（其他 chunk 均有校验） | 需“播放/录制电影期间载入恶意 `.fcs`” |
| **S-05** | minizip 成员名**不保证 NUL 结尾**（`size_filename ≥ 缓冲` 时跳过写 `'\0'`）⇒ `item.name.assign(filename)` 栈越界读 | `src/utils/unzip.cpp:974-980` ← `src/drivers/Qt/fceu_archive.cpp:61,79` | 成员名 ≥512 字节 |
| **S-06** | 归档条目尺寸 `int64→int` 截断 ⇒ 负值/巨量 `resize` 抛未捕获异常 ⇒ 进程终止；解压无上限 ⇒ 压缩炸弹 | `src/drivers/Qt/fceu_archive.cpp:309,335`；`src/file.cpp:250-253`；`unzip.cpp:1171-1172` | 打开任意压缩包 |
| **S-07** | `.fm2` 的 `romFilename`/`guid`/`comment` 可含 NUL ⇒ `CString::new(s).unwrap()` panic；release `panic="abort"` 且全树 **0 处 `catch_unwind`** ⇒ 进程终止 | `src/rust/crates/fceux11-formats/src/movie.rs:1002` | 打开恶意 `.fm2` |
| **S-08** | `.fcm` 旧格式录像 `framecount`/`moviedatasize` 无上限 ⇒ `records.resize` 抛 `bad_alloc` 未捕获 | `src/oldmovie.cpp:198-232,248` | 打开恶意 `.fcm` |
| **S-12** | GBA 存档反序列化把 `working_ram`/`working_iram`/`sram` 当任意长度 `Vec<u8>` 读入，而总线按固定下标索引；`apply_state` 只校验 ROM 指纹不校验内存长度 ⇒ 下标越界 panic ⇒ 进程终止 | `src/rust/crates/gba-core/src/cpu/hardware/internal_memory.rs:689-696,739-751,795-796`；`src/rust/src/gba/frame.rs:596-613` | 加载恶意 GBA 存档 |
| **S-13** | IPS 解析的 `fgetc` 返回 EOF 未检查 ⇒ 极小 `.ips` 即可**确定性改写 ROM 64 KiB**（内容篡改） | `src/file.cpp:104-123` | 打开 ROM |
| **S-14** | LQ 音频 FFI **长度单位错配**：C++ 传入 16.16 域的 `end`（≈11,740），Rust 按“i32 槽位数”构造切片，而 `Wave` 仅 `int32_t[2560]` ⇒ 构造**超长切片（UB）**；当前板写入下标 `v>>4`（≤733）**仍在界内**，故未构成实际越界写，但 FFI 契约已被违反，任何按 `out[v]` 索引的板将立即越界 | `src/mapper_rust_bridge.cpp:345-351`；`src/rust/crates/fceux11-mapper/src/ffi.rs:669-719`；`src/rust/crates/fceux11-mapper/src/boards/vrc6.rs:507-587`；`src/sound.h:38`（`Wave[2048+512]`） | 装载 mapper 24（VRC6）+ LQ 音频 |

> **对分线原始结论的更正**：Rust 线将 S-14 判为“越界写约 36 KB（High）”。经复核：`Wave` 与 `WaveFinal` 是**两个独立数组**（`src/sound.h:38-39`），**不存在别名冲突**；且 LQ 全部写入路径均用 `idx = v>>4`，最大索引 ≈733 < 2560 ⇒ **实际不越界**。真实问题是**构造了超过分配长度的 Rust 切片（UB）**与**FFI 前置条件被调用方违反**，故定为 **Medium（UB + 契约违反）**。

### 4.2 脚本沙箱与配置（3 条）

| ID | 标题 | 位置 |
|---|---|---|
| **S-10** | **配置文件投毒 → 启动时自动执行任意 Lua**：`fceux.cfg` 中 `SDL.LuaScript = <path>` 会在每次启动时被加载执行（`setOption` 只清内存不清磁盘）；配置文件默认落在**程序目录**（该目录按 readme 要求可写） | `src/drivers/Qt/config.cpp:758`（选项注册）；`src/drivers/Qt/fceuWrapper.cpp:1145-1162`（启动时执行）；`src/drivers/common/configSys.cpp:719-723,780-785`（磁盘键名 = 内部名）；`src/drivers/common/configSys.cpp:30`（`fceux.cfg`） |
| **S-11** | **Lua 引擎零沙箱**：`Lua::new()` 加载 `StdLib::ALL_SAFE`（含 `io`/`os`/`package`），Lua 5.1 base 库另带 `dofile`/`loadfile`/`loadstring` ⇒ 脚本具备 `os.execute`、任意文件读写/删除能力 | `src/rust/crates/fceux11-lua/src/lib.rs:289`；mlua 0.10.5 / lua-src 547.0.0 (Lua 5.1.5) |
| **S-15** | 「解压即运行」场景下的**配置劫持**面：配置与最近 ROM 列表落在 exe 目录且含绝对路径 ⇒ 公共目录下的隐私泄露 + 配置投毒（同 S-10） | `src/drivers/Qt/config.cpp:447-496`；`src/drivers/Qt/ConsoleRecentRom.cpp:184-198` |

> **S-10 × S-11 组合链**：攻击者只需在用户运行便携版 FCEUX11 的目录中投放 `fceux.cfg`（含 `SDL.LuaScript = evil.lua`）+ `evil.lua` ⇒ **启动即任意代码执行**。这是本次审计中最值得关注的“低门槛”链条。

### 4.3 供应链 / CI（7 条）

| ID | 标题 | 位置 | 前提 |
|---|---|---|---|
| **S-16** | 三个 workflow 共 **24 处 `uses:` 无一 pin 到 commit SHA**，含 `lukka/get-cmake@latest`、`dtolnay/rust-toolchain@stable` 两个浮动引用 ⇒ action 仓被投毒即可在 runner 执行任意代码并窃取 `GITHUB_TOKEN` | `f11qa.yml:117,126,131,136,142,182,206,308,335,711`；`release.yml:70,132,164,170,182,193,198,203,294,306,310`；`pages.yml:29,31,35,47` | CI 触发 |
| **S-17** | `release.yml` 把 `workflow_dispatch` 的 `inputs.version` / `inputs.wait_timeout_minutes` **直接插值进 bash**，且版本校验发生在赋值之后 ⇒ 命令注入 | `release.yml:78-88`、`:150` | **需仓库写权限**（写权限本身已等价于可改 workflow，故实际风险为纵深防御缺失，定 Medium） |
| **S-18** | blargg 测试 ROM 从**可变 `master`** 下载、仅校验 `size>256`、失败不 `exit 1` ⇒ 未校验字节进入 `LoadGame` 解析面 | `scripts/download_blargg_roms.ps1:24,367-381,405-408` | CI 触发 |
| **S-19** | ROM 镜像信任模型：以 **tag 优先于钉死的 commit SHA**；`SHA256SUMS.txt` 与 ROM **同源**（自证）；blargg 树整棵复制不逐文件校验 | `scripts/fetch_roms_from_mirror.py:110-113,148-180,374-391` | CI 触发 |
| **S-20** | 发布制品**无 SHA-256 / 签名 / attestation**，跨 job 无 artifact digest 核对（全 workflow 搜 `attest|checksum|sha256|provenance|cosign|gpg` = 0 命中） | `release.yml:293-299,310-313,376-378` | 维护者 |
| **S-21** | `setup_vcpkg.ps1` **下载即执行远端 `.bat`** | `scripts/setup_vcpkg.ps1:30,33,38` | 维护者/开发机 |
| **S-22** | `f11qa.yml` **缺 `permissions:` 块**（`release.yml` 有 `contents: write`，且 workflow 级施加全部 job） | `.github/workflows/f11qa.yml`；`release.yml:52-54` | CI 触发 |

### 4.4 其它（3 条）

| ID | 标题 | 位置 |
|---|---|---|
| **S-23** | libarchive **对每一个被打开的文件**执行 `archive_read_support_format_all` + `support_filter_all` ⇒ 7z/rar/zip/tar/cab/iso/xar… 全部原生解析器暴露给任意输入（含 `.nes`）；且**归档成员数量无上限** ⇒ 内存耗尽 | `src/drivers/Qt/fceu_archive.cpp:109-123`；`src/file.cpp:289`（每次读文件都扫描归档） |
| **S-24** | gzip 路径**先全量解压统计长度再整体读入**，无上限 ⇒ 压缩炸弹内存耗尽 | `src/file.cpp:337-347` |
| **S-25** | 归档成员名中的 `../` 会保留在 `.ips` 路径的**目录部分** ⇒ 读取旁置 IPS 时可被引导到**攻击者指定相对路径**（读侧穿越；写侧已确认安全） | `src/file.cpp:388,395`；`src/file.cpp:156-160`；`src/file.cpp:791-796`（`FileBase` 仅取 basename） |

---

## 5. Low / Info 级发现（18 条）

| ID | 标题 | 位置 |
|---|---|---|
| S-26 | `netplay` `FetchFile` 在 `clen<4` 时越界读（**当前不可达**：传输层已打桩、`QtNetplay` 全 stub） | `src/netplay.cpp` |
| S-27 | 金手指解析的指针算术会读到栈残留 | `src/cheat.cpp` |
| S-28 | 调试构建下 NES2 指数倍率计算的移位 panic（release 不受影响） | `src/rust/crates/fceux11-formats/src/ines.rs` |
| S-29 | V2 savestate 的 `chunk_count` 来自文件 ⇒ `with_capacity(4G)` 预分配 128 GiB（24 字节文件即可） | `src/rust/crates/fceux11-formats/src/state_file.rs:229,314` |
| S-30 | UNIF `chunk_len` 达 `u32::MAX` 时 `uppow2` 回绕 ⇒ `memset` 长度下溢（需 2 GiB+ 文件，理论可达） | `src/rust/crates/fceux11-formats/src/unif.rs`；`src/unif_load.cpp:208` |
| S-31 | `resolve_mem` 不校验 op 的 offset/size 是否落在 cell 内（当前所有板均为常量⇒不可达，但新增板易踩） | `src/mapper_rust_exec.cpp` |
| S-32 | 存档**文件路径**读取未校验 `fread` 实际字节数（缓冲区路径已校验，两条路径口径不一致） | `src/state.cpp:220-253` |
| S-33 | `copy_dependencies.ps1` 打包 DLL **无白名单**，可能把非预期 DLL 随包分发 | `scripts/copy_dependencies.ps1:196-207` |
| S-34 | 发布构建仍保留诊断/测试探针：可令进程在**任意目录写文件**（`FCEUX11_CRASH_DIR`/`GBA_PROBE_OUT`/`FCEUX11_A4_WAVEDUMP`/`FCEUX11_A3_XDUMP`）或**故意崩溃**（`FCEUX11_TEST_CRASH`） | `src/crash_handler.cpp:300`；`src/rust/src/gba/frame.rs:3644`；`src/sound.cpp:1503`；`src/video.cpp:417`；`src/drivers/Qt/main.cpp:401` |
| S-35 | `build.rs` 通过 **PATH 查找 `cbindgen.exe`** 而非使用钉住的 build-dependency | `src/rust/build.rs:172-193` |
| S-36 | CI 缓存 `restore-keys` 过宽（`vcpkg-`），且缓存了 `~/.cargo/git` | `.github/workflows/f11qa.yml`；`release.yml:178-179` |
| S-37 | 上游作者私人绝对路径硬编码在随包分发的 Lua 示例中 | `output/luaScripts/m_utils.lua:211` |
| S-38 | 文档与历史脚本共 33 处 `C:\Users\ikrx2` 用户名泄露（构建痕迹，非凭据） | `docs/**`、`scripts/archive/**` |
| S-39 | `DLL_DEPENDENCIES.md` 承诺 `cmake --install`，但全仓**无 `install()` 规则** | `DLL_DEPENDENCIES.md:18` |
| S-40 | `COPYRIGHT_AUDIT.md` 仍引用已删除的 `ci.yml` | `COPYRIGHT_AUDIT.md:1102-1103` |
| S-41 | `genGitHdr.bat` 参数未加引号、URL 未转义 | `scripts/genGitHdr.bat:2,17` |
| S-42 | `mlua` 的 `vendored` 特性使**构建期下载 Lua 源码**（待验证该版本 `build.rs` 是否校验 tarball SHA-256） | `src/rust/crates/fceux11-lua/Cargo.toml`；`Cargo.lock`（lua-src 547.0.0） |
| S-43 | 12 个语言页全部外链 Google Fonts ⇒ 访客 IP 外泄面（无其它追踪、无 `innerHTML`/`eval`） | `web/**/index.html` |
| S-44 | Lua 引擎 `AtomicPtr<LuaEngine>` 承载 `&mut` ⇒ 理论别名 UB；且源码注释与实际调用图不一致（注释称 GUI 线程只调 init/shutdown，实际还调 `load_script`/`stop`） | `src/rust/crates/fceux11-lua/src/lib.rs:22-66` |

---

## 6. 公开 CVE 对照核验（以本地代码为准）

| CVE | 描述 | 本仓状态 | 核验证据 |
|---|---|---|---|
| **CVE-2026-142492** | FCEUX ≤2.8.0 `ApplyIPS()` 零长度 RLE 堆溢出（CVSS 8.5） | **未修复 → S-01** | `src/file.cpp:125-129` 仍为 `do{...}while(--size)`；与上游修复提交 `245b4190…` 逐字对照 |
| **CVE-2026-136918** | UNIF `MAPR` 长度回绕 → `SetBoardName()` 堆越界写（CVSS 8.5） | **不适用（已结构性消除）** | Rust 解析器 `unif.rs:1035` 对 `offset+chunk_len > file_len` 硬失败；板名改为**显式长度**拷贝 `unif_load.cpp:226-237`（无按长度分配⇒回绕路径不存在）；`unif.rs:1067-1074` 长度硬钳制 |
| **CVE-2026-136919** | NES 2.0 指数倍率 PRG 尺寸整数溢出（mapper 53/198/228/547）堆越界写（CVSS 8.5） | **不适用（已加固）** | 尺寸迁 Rust（`cart.rs:91-94` `wrapping_mul` + `>>14`）；C++ 拷贝长度**钳制**到已分配大小 `ines_load.cpp:217-224/252-254`（注释显式点名这 4 个 mapper）；`prg_size` 为 `u32`，极端值截断为 0 时 `memcpy` 长度为 0；`ines.rs:1053-1056` 另有文件长度检查 |
| **CVE-2024-32258** | fceux 网络服务器路径穿越（CVSS 8.8） | **不适用（代码归档、不参与构建）** | `src/archived/fceux-server/**` 在 `CMakeLists.txt`/`src/CMakeLists.txt` 中 **0 引用**（且源文件清单为显式列举，无 GLOB）；不随发布包分发 |
| FCEUX 2.8.0 其他修复 | “ROM、录像与文件解析的多处内存安全修复”；录像负长度头 abort（#858）；iNES 改用原始 PRG/CHR 尺寸 | **已采纳** | 录像负长度：`src/rust/crates/fceux11-formats/src/movie.rs:315-324`；iNES 原始尺寸语义：`src/ines_load.cpp:217-232` + `src/rust/.../ines.rs:1036-1046` |

---

## 7. “已核查未发现”汇总（负面结论同样重要）

| 类别 | 结论与依据 |
|---|---|
| 暗藏恶意代码 | blob 2124/2124 一致；无 PE/ELF/Mach-O；无 MZ 头误报；无熵 >7.5 的可执行载荷；无 `os.execute`/`io.popen`/`loadstring`/`dofile`/网络请求的 Lua；web 无第三方 JS 追踪、无 `innerHTML`/`eval`、无缺 `noopener` |
| 压缩包路径穿越（Zip Slip） | 归档**只读入内存**、从不落盘解包 ⇒ 无写侧穿越 |
| 命令注入（产品代码） | 全仓产品代码**零** `QProcess`/`ShellExecute`/`system()`/`CreateProcess`/`WinExec` |
| 网络回连 / C2 | 产品代码**零网络客户端**；`QtNetplay` 全 stub；`netplay.cpp` 传输层已打桩 |
| 凭据 / 密钥 | 无硬编码令牌/私钥；DEEPL/GOOGLE key 走环境变量；`GITHUB_TOKEN` 只经 `env:` 传递 |
| CI 高危触发器 | 无 `pull_request_target`/`workflow_run`/`issue_comment`；`github.event.*` 未被插值 |
| 构建写系统目录 | CMake 无 `FetchContent`/`ExternalProject`/`file(DOWNLOAD)`、**无 `install()` 规则** |
| Rust 供应链 | 173 crate 全部 crates.io、无 git/path 外部依赖、lock 全带 checksum；已知 advisory 逐条比对**均不受影响** |
| 高危 unsafe 模式 | `set_len` 0 处、`get_unchecked` 0 处、`transmute` 仅 1 处（已查）、`from_raw_parts` 115 处**全部逐一核对了长度前置条件** |
| GBA 解耦约束 | `src/rust/src/gba/decoupling.rs` 三条守卫固化（C ABI 单一调用点 + 文件白名单 + 禁入命名） |
| 崩溃转储外发 | 仅写本地 `<base>/crashes/`；未检出任何外发代码 |
| 文档提示注入 | 956 个文档/脚本按注入模式扫描 **0 命中**；Unicode 隐藏字符仅 3 处 BOM |
| 归档服务器 | 不参与构建、不随包分发；与 0.0.5 tarball 差异仅 4 处可移植性补丁（**无后门**） |

---

## 8. 修复优先级

| 优先级 | 动作 | 对应 |
|---|---|---|
| **P0** | 回合上游 IPS 修复（`do/while` → `while(size--)`）+ `fgetc` EOF 检查 + 「自动应用旁置 IPS」加开关；新增回归测试 | S-01, S-13 |
| **P0** | 删除 `gwavi.cpp` 的死变量 `indent` 与两行赋值 | S-02 |
| **P0** | `getFileBaseName` 增加容量参数并截断；修正 `unzip.cpp` 成员名 NUL 结尾 | S-03, S-05 |
| **P1** | 为 savestate chunk-6/7 路径补 `sformat_validate` 前置校验；`pos` 改 `size_t` | S-04 |
| **P1** | 归档条目尺寸改无符号并设上限（≤512 MiB）；限制归档成员数量；检查 `unzReadCurrentFile` 返回值 | S-06, S-23 |
| **P1** | Lua 沙箱：移除 `os`/`io.popen`/`package`，或限定文件根目录；**把 `SDL.LuaScript` 从配置文件自动执行改为仅 CLI/显式确认** | S-10, S-11 |
| **P1** | 全部 `uses:` pin 到 40 位 commit SHA（替换 `@latest`/`@stable`）；`release.yml` 输入改 `env:` 传入并先校验后使用；`f11qa.yml` 补最小 `permissions` | S-16, S-17, S-22 |
| **P2** | `.fm2` / `.fcm` / GBA 存档：长度与 NUL 校验；避免 `unwrap()` 于外部数据；为 FFI 边界补 `catch_unwind` 或改为返回错误码 | S-07, S-08, S-12 |
| **P2** | 修正 LQ 音频 FFI 的长度单位（传 `end>>4` 而非 `end`），或让 `audio_out` 接受“元素数”语义 | S-14 |
| **P2** | 发布流程补 `SHA256SUMS.txt` + attestation + artifact digest 核对；blargg ROM 钉 SHA + 逐文件哈希 | S-18, S-19, S-20 |
| **P3** | 移除或显著标注 `src/archived/fceux-server`（含已知 CVE 的历史代码与 tar 包） | Info/§4.4 |
| **P3** | 清理调试探针（发布构建剔除 `FCEUX11_TEST_*`/`GBA_PROBE_*`）、修正文档与脚本中的私人路径与用户名 | S-34, S-37, S-38 |

---

## 9. 声明

本报告为**静态分析**结论：未编译、未运行、未动态验证。所有“可利用性”判断基于代码路径与数据流推演，落地前建议以 ASan/UBSan（仓库已提供 `FCEUX11_ASAN` / `FCEUX11_UBSAN` 选项）与 Miri 复核，重点验证 S-01、S-02、S-03、S-04、S-05、S-14。

六份分线详查报告（含逐条代码引用、覆盖文件清单与已核查项）见 `SecurityReview/findings/`。若需针对任一具体缺陷做定点复核或协助编写回归测试，可直接指定 ID。

---

## 附：分线详查报告索引

| 文件 | 内容 |
|---|---|
| `SecurityReview/findings/A_supplychain.md` | 构建/CI/供应链：22 条发现 + 逐项已核查清单 |
| `SecurityReview/findings/B_cpp_core.md` | C++ 核心：12+ 条发现 + CVE 复核 + 探针清单 |
| `SecurityReview/findings/C_qt_drivers.md` | Qt/驱动/归档/媒体：14 条发现 + 三态覆盖清单 |
| `SecurityReview/findings/D_rust_parsers_ffi.md` | Rust/FFI：unsafe 统计、14 条发现、379 个导出逐个核对 |
| `SecurityReview/findings/E_gba_lua.md` | GBA/Lua/测试设施：14 条发现 + 20 条已核查未发现 |
| `SecurityReview/findings/F_artifacts.md` | 资产/载荷：1030 项魔数与熵盘点、tarball 成员清单、注入扫描 |
