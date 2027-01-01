# B 线审计报告 —— FCEUX11 C++ 核心（解析器 / 文件 / 存档 / 录像 / 网络）

> 审计对象：`D:\Desktop\FCEUX11-main`（快照与公开上游 Laffinty/FCEUX11 commit `2e24cb15c77b` 一致）
> 审计线：C++ 核心（`src/` 根级装载器、存档/录像、cheat/归档/压缩、内存与进程、netplay、遗留 server）
> 方法：**纯静态分析**（只读 `read` / `grep` / `glob` 与只读 PowerShell）。未编译、未运行、未修改任何产品文件。
> 攻击模型：用户打开不可信文件（`.nes/.unf/.fds/.nsf/.gba/.zip/.gz/.ips/.fm2/.mc2/.cht/.pal/.lua/.fc0/.fcs` 等）、不可信存档/录像/补丁；ROM/存档字节完全可控。
> 交叉引用：Rust 解析器本体属 rust-ffi 线；本报告只在「C++ ↔ Rust 边界」处引用其代码作为可达性证据。

---

## 1) 范围与方法

**范围**：`src/` 根级的 C++ 代码——ROM 装载链（iNES / UNIF / FDS / NSF / GBA 入口）、存档（savestate）两条解析路径、录像（FM2/FCM/oldmovie）、金手指（cheat）文件、归档与压缩（minizip / libarchive）、配置与调色板、内存封装、崩溃处理器、日志与诊断、netplay 与遗留 server。

**方法**：
1. 逐文件定位「长度字段来自文件」的所有落点，检查 (a) 长度是否有符号/截断、(b) 分配大小与写入长度是否同一表达式、(c) 指针算术是否越界、(d) 比较是否用无符号。
2. 对每个外部输入面反推调用链（用户动作 → 驱动层 → 核心层 → 解析器），判定可达性前提。
3. 对「已确认结论」做独立复核（不复用既有结论的推理链），并对每个衍生假设逐条给出成立/不成立。
4. 环境变量与测试探针逐个枚举，判定其是否可能被不可信**文件**输入触发。

**排除范围**：Rust crate 内部实现、Qt 界面层（qt-drivers 线）、GBA 核心（gba-lua 线）、构建与供应链（supplychain 线）。`src/drivers/Qt/*` 仅在与核心解析边界相关处被引用。

---

## 2) 发现表

| ID | 标题 | 级别 | 置信度 | file:line | 前提 | 影响 | 修复 |
|---|---|---|---|---|---|---|---|
| B-01 | IPS 的 RLE 记录长度字段为 0 时，`do{…}while(--size)` 使 `uint16 size` 下溢为 0xFFFF，越界写最多 65536 字节 | **High** | 高 | `src/file.cpp:104-130` | 打开 ROM 且其同目录存在攻击者可控的 `<rom>.ips`（自动应用，见 `src/file.cpp:392-396`） | 堆缓冲区溢出写 → 进程崩溃，进一步可能受控内存破坏 | RLE 分支改为 `for (uint32 i=0;i<size;i++) start[i]=b;`（并对 `size==0` 直接跳过）；写前校验 `offset+65536 <= fp->size` 或先扩容到 `offset+size` 后再写 |
| B-02 | IPS 解析中 `fgetc()` 的 EOF 未检查，EOF 被当作 0xFFFF 长度 / 0xFF 填充值 | Medium | 高 | `src/file.cpp:104-111`, `src/file.cpp:123` | 同 B-01 | 不构成内存破坏，但可让攻击者用截断的 `.ips` 把 ROM 的最多 64 KiB 区域确定性地改写为 0 / 0xFF（篡改被执行内容） | 每次 `fgetc` 检查 `!= EOF`；长度字段读取失败即中止该记录 |
| B-03 | 存档 chunk 6（电影状态）未经 SFORMAT 结构校验即进入 `ReadStateChunkFromBuffer`，其 `pos` 为 `int` 且 `pos += tsize` 发生有符号溢出 → 野指针越界读 | Medium | 中高 | `src/state.cpp:256-293`（尤其 `:278`、`:290`）, 调用点 `src/state.cpp:636-638` | 在**播放或录制电影期间**加载攻击者构造的 `.fcs` 存档，且该存档含 type=6 的 chunk | 负偏移野指针读 → 段错误（DoS）；若野读恰好命中 `"FCNT"` 标签且长度=4，可向全局 `currFrameCounter` 写 4 字节 | 对 chunk 6 也调用 `fceux11_rust_sformat_validate()`；把 `pos`/`end`/`tsize` 全部改为 `size_t`/`uint64`，比较写成 `tsize > (size_t)(end - pos)` |
| B-04 | 旧 `.fcm` 电影格式的 `framecount` / `moviedatasize` 完全来自文件且无上限 | Medium | 高 | `src/oldmovie.cpp:198-232`, `src/oldmovie.cpp:248` | 用户在 Qt 打开对话框里打开 `.fcm`（可达点 `src/drivers/Qt/fceuWrapper.cpp:844`） | `md.records.resize(framecount)` 未捕获 `std::bad_alloc` → 未捕获异常 → 进程终止；`moviedata.resize(moviedatasize)` 最高 4 GiB → 内存耗尽；`framecount` 迭代造成 CPU 挂起 | 载入前按文件实际长度推导上限（`framecount ≤ 文件长度/最小帧字节`），`resize` 包 try/catch 并用 `length_error`/`bad_alloc` 双捕获 |
| B-05 | zip 条目的 `uncompressed_size` 被 64→32 位截断后又被当作 `int` 使用，负值/巨值导致巨额分配或未捕获异常 | Medium | 中 | `src/file.cpp:247-253`（`int size = ufo.uncompressed_size;`）、截断点 `src/utils/unzip.cpp:1171-1172`、同类路径 `src/drivers/Qt/fceu_archive.cpp:223-237` | 用户打开攻击者构造的 `.zip`（内含 `.nes/.fds/.nsf/.unf/.nez` 条目以命中 `TryUnzip` 的选择逻辑） | `size<0` → `EMUFILE_MEMORY(size)` → `std::vector::resize` 抛 `length_error`/`bad_alloc`（未捕获）→ 崩溃；`size` 接近 2 GiB → 内存耗尽 | 改用 `size_t`/`uint64_t` 承接 `uncompressed_size`；对 `uncompressed_size > 文件大小` 的条目直接拒绝；对分配失败做异常兜底 |
| B-06 | `netplay.cpp` 的 `FetchFile()` 在 `clen < 4` 时越界读 4 字节，且 `clen - 4` 无符号下溢后作为 zlib 源长度 | Medium（代码）/ **不适用（可达性）** | 高（代码）/ 高（不可达） | `src/netplay.cpp:164-207`（`:190`、`:199`） | 需要恶意 netplay 对端 | 堆越界读 + zlib 从野指针解压 → 崩溃或把堆内容写入临时文件（随后作为 cheat 解析） | 加 `if (clen < 4) { NetError(); return 0; }`；检查 `uncompress()` 返回值后再使用 `len` |
| B-07 | 归档成员名参与 `.ips` 文件名的拼接，可构造目录穿越式读取 | Low | 中 | `src/file.cpp:387-389`（`logicalPath = 目录 + 成员名`）、`src/file.cpp:156-160`、拼接点 `src/file.cpp:394-395` | 攻击者提供含 `../` 成员的 zip，且本地恰有对应路径的 `.ips` 文件 | 越界读取一个本地文件并作为 IPS 解析（随后可触发 B-01）；只读、无写 | 拼接前对成员名做 basename 归一化，拒绝含路径分隔符的名字 |
| B-08 | 金手指文件解析中 `&tbuf[固定偏移]` 的指针算术越过字符串尾部，读到上一行残留（未初始化）字节 | Low | 中 | `src/cheat.cpp:264`, `src/cheat.cpp:271` | 打开攻击者构造的 `.cht`/cheats 文件并触发 `FCEU_LoadGameCheats` | 名称字段带入未初始化的栈残留字节（同进程内信息泄露，且会被写回 cheat 文件） | 改为按实际解析出的分隔符定位名称起点，并保证 `tbuf` 每次循环清零 |
| B-09 | `ApplyIPS()` 每次应用都泄漏一份 `FCEU_malloc` 的缓冲 | Low | 高 | `src/file.cpp:77`, `src/file.cpp:152-153` | 打开任何带 `.ips` 的 ROM | 内存泄漏（每次装载泄漏一份 ROM 大小的缓冲） | 用 `std::unique_ptr`/`FCEU_free` 释放；或直接原地构造 `EMUFILE_MEMORY` |
| B-10 | 崩溃 minidump 落盘位置可由环境变量任意指定，且转储内容含完整进程内存 | Info | 高 | `src/crash_handler.cpp:294-325`, `src/crash_handler.cpp:327-359` | 攻击者能设置进程环境变量 | 本地敏感信息落盘（凭据/内存内容）；**不可由不可信文件触发** | 限制 dump 目录为基目录下的固定子目录；转储前脱敏 |
| B-11 | 日志 sink 与诊断对话框写出本机绝对路径、日志路径、崩溃目录 | Info | 高 | `src/drivers/Qt/log_sink.cpp:71-90`, `src/drivers/Qt/diagnostics_report.cpp:85-190` | 本机用户 | 轻度本地路径泄露；**不可由不可信文件触发** | 对外分享前做路径脱敏 |
| B-12 | NES 2.0 指数倍率 `(1u32 << e)` 的 `e` 可达 63 → debug 构建移位溢出 panic | Low | 中 | `src/rust/crates/fceux11-formats/src/cart.rs:91-93`, `src/rust/crates/fceux11-formats/src/cart.rs:126-128` | debug 构建 + 恶意 `.nes` | debug 构建 panic（DoS）；release 构建移位被掩码且被文件长度检查挡住 → **CVE-2026-136919 判定「不适用」成立** | 用 `checked_shl` / 先把 `e` 钳到 31 |

---

## 3) 每条发现的证据链与可达性推演

### B-01（High）IPS RLE 零长度 → 堆越界写 64 KiB

**代码证据**（`src/file.cpp:104-130`，逐字）：

```c
104			size=fgetc(ips)<<8;
105			size|=fgetc(ips);
106			if(!size)	/* RLE */
107			{
...
110				size=fgetc(ips)<<8;
111				size|=fgetc(ips);
...
115				if((offset+size)>static_cast<uint32>(fp->size))
116				{
118					char *newbuf = static_cast<char*>(FCEU_realloc(buf,offset+size));
119					buf=newbuf;
120					memset(buf+fp->size,0,offset+size-fp->size);
121					fp->size=offset+size;
122				}
123				b=fgetc(ips);
124				start=buf+offset;
125				do
126				{
127					*start=b;
128					start++;
129				} while(--size);
130			}
```

**推演**：
- `size` 声明为 `uint16`（`src/file.cpp:96`）。
- RLE 记录：长度字段为 0 时进入该分支；随后从文件读出的 RLE 计数可以**恰好为 0**（IPS 规范允许的 2 字节计数 = 0）。
- 扩容守卫用的是 **RLE 计数**（`:115`），即 `offset+0 > fp->size`；当 `offset <= fp->size` 时守卫为假 → `buf` **不扩容**。
- `do{…}while(--size)`：第一次迭代写入 1 字节，随后 `--size` 把 `0` 变成 `0xFFFF` → 循环继续，直到 `size` 自减回 0 → 共写入 **1 + 65535 = 65536 字节**，起点为 `buf+offset`。
- 结论：`buf` 的有效容量为 `max(fp->size, offset)`，而写入长度是 `offset + 65536` → **堆溢出最多 65536 字节**（溢出量随 `fp->size - offset` 变化）。

**可达性**：`src/file.cpp:392-396`

```c
392		applyips:
393			//try to open the ips file
394			if(!ipsfile && !ipsfn)
395				ipsfile=FCEUD_UTF8fopen(FCEU_MakeIpsFilename(DetermineFileBase(fceufp->logicalPath.c_str())),"rb");
396			ApplyIPS(ipsfile,fceufp);
```

`FCEU_fopen` 以 `ipsfn == nullptr` 被 ROM 装载链调用 → 进入 `applyips` 标签 → **自动打开 ROM 同目录下的 `<rom>.ips` 并应用**。因此攻击者只需让受害者打开 `game.nes`，且同目录存在攻击者提供的 `game.ips`（例如通过下载压缩包解压到同一目录、或共享目录中的恶意补丁）→ 触发。

**对既有结论的独立复核**：
- ✅ 「`uint16 size` 下溢为 0xFFFF，越界写 65536 字节」——**成立**（本报告独立复算为 65536 字节，含首字节）。
- ✅ 「扩容守卫因 size==0 恒假」——**成立**（守卫用的是 RLE 计数，0 时不会扩容）。
- ❌ 「`realloc` 未判空」——**不构成独立缺陷**：`FCEU_realloc` 在 `size != 0` 且失败时调用 `FCEU_abort()`（`src/utils/memory.cpp:122-135`），不返回 NULL；`size == 0` 时返回 NULL 是实现定义行为且 C 标准允许。因此不存在「NULL 指针被使用」路径。
- ❌ 「`offset+size` 整数溢出」——**不成立**：`offset` 为 24 位（`(header[0]<<16)|(header[1]<<8)|header[2]`，`src/file.cpp:95`），最大 `0xFFFFFF`；`size` 为 16 位，最大 `0xFFFF`；和 ≤ `0x100FFFE`，**不会溢出 uint32**。
- ❌ 「`fgetc` 返回 EOF」造成越界——**不成立**（EOF 只会让长度变 `0xFFFF`、填充值变 `0xFF`）：此时 `offset+0xFFFF` 与 `fp->size` 的比较仍会保证分配足够（RLE 分支的扩容守卫用的就是这个 `0xFFFF`），写入长度也等于同一个 `size` → 仍在界内。该问题的实质是**内容篡改**而非内存破坏，已单列为 B-02。
- ❌ 「patch 记录可无限增长 `fp->size` 造成内存耗尽」——**不成立**：`offset` 是 24 位，`fp->size` 上限为 `0xFFFFFF + 0xFFFF ≈ 16.8 MB`，**有界**。
- ⚠️ 「buf 与 `fp->size` 失配」——**部分成立**：`ApplyIPS` 用 `buf`（`FCEU_malloc`）写，但 `fp->size` 被同步更新；最后 `new EMUFILE_MEMORY(buf, fp->size)`（`:152`）以 `fp->size` 为长度复制，**此时 `buf` 的实际容量 ≥ `fp->size`，不会读穿**；但 `buf` 本身**从未被 `FCEU_free`** → 内存泄漏（B-09）。

**修复建议**：把 `:125-129` 改成
```c
for (uint32 i = 0; i < size; i++) buf[offset + i] = (uint8)b;
```
并在进入分支前 `if (size == 0) { /* 读掉 1 个填充字节后跳过 */ }`；同时把扩容守卫改成以「写入上界」`offset + size`（RLE 分支写入长度就是 `size`）为准，并加 `offset + size <= fp->size` 的显式检查后再写。

---

### B-02（Medium）IPS 的 EOF 未检查 → ROM 内容被确定改写

**代码证据**：`src/file.cpp:104-105`（长度字段）、`:110-111`（RLE 计数）、`:123`（填充字节）三处 `fgetc()` 均未检查 `EOF`（返回 -1）。

**推演**：
- 文件在长度字段处截断 → `size = (uint16)((-1 << 8) | -1) = 0xFFFF` → 进入**普通补丁**分支 → `:115/:134` 扩容到 `offset+0xFFFF` 并把新增区域 `memset` 为 0 → `:142` 的 `fread` 读不满 → 只打印一条警告 → **ROM 的 `offset` 处 64 KiB 被清零**。
- 文件在 RLE 计数处截断 → `size = 0xFFFF` → RLE 分支扩容到 `offset+0xFFFF` → 循环用 `b = (char)EOF = -1`（即 `0xFF`）填充 65535 字节。
- 文件在填充字节处截断 → `b = 0xFF`。

**影响**：攻击者可以用一个**极小**的 `.ips` 文件（几字节）确定性地把 ROM 的指定区域改成 0 或 0xFF，从而改变模拟器执行的内容（例如把 PRG-ROM 的一段清零）。这不是内存破坏，但对「打开不可信文件」的攻击模型而言是一个可用的**内容篡改原语**，并且与 B-01 共用同一触发路径。

**修复**：`fgetc()` 返回值检查 `< 0` 即视为该记录结束并中止整个 IPS 解析。

---

### B-03（Medium）存档 chunk 6 未校验 → `pos` 有符号溢出 → 野指针读

**代码证据**（`src/state.cpp:256-293`，逐字）：

```c
256	static bool ReadStateChunkFromBuffer(const uint8_t* data, int size, SFORMAT *sf)
257	{
258		SFORMAT *tmp;
259		int pos = 0;
260		int end = size;
...
276		if((tmp=CheckS(sf,tsize,toa)))
277		{
278			if(pos + static_cast<int>(tsize) > end)
279				return false;
...
290		pos += tsize;
```

**调用点差异（关键）**：`src/state.cpp:599-607` 的 `deserializeSformatChunk` 先做 `fceux11_rust_sformat_validate(data,size)`，而 **`src/state.cpp:636-638` 的 chunk 6 分支直接调用 `ReadStateChunkFromBuffer`，没有任何校验**：

```c
636			case 6:
637				if (FCEUMOV_Mode(MOVIEMODE_PLAY | MOVIEMODE_RECORD | MOVIEMODE_FINISHED)) {
638					if (!ReadStateChunkFromBuffer(data, size, FCEUMOV_STATEINFO)) ret = false;
```

**推演**：
- 攻击者构造 chunk 6 的 SFORMAT 流：`["XXXX"(4 字节)][tsize = 0x80000000]`。
- `CheckS`（`src/state.cpp:197-218`）按 4 字节标签匹配 `FCEUMOV_STATEINFO`（其唯一条目是 `"FCNT"`，见 `src/movie_playback.cpp:63-66`）→ 不匹配 → 返回 0 → 走 `else`（即 `:290` 的 `pos += tsize`）。
- `pos` 初值 8；`pos += tsize` 中 `tsize` 为 `uint32`，`pos` 为 `int` → `8 + 0x80000000` 溢出 → `pos` 变为**负数**（约 -2147483640）。
- 循环条件 `pos < end` 仍成立 → 下一轮 `memcpy(toa, data + pos, 4)`（`:268`）从**野地址**读 4 字节 → 段错误（`data` 为堆缓冲，`data + (-2GB)` 基本必为未映射）。
- 若野读恰好落在可读页且随后的 4 字节恰好等于 `"FCNT"` 且 `tsize == 4`，则 `:281/:283` 的 `memcpy` 会把 4 字节**写入全局 `&currFrameCounter`** → 受控全局写（可能性低，但存在）。

**为何其它 chunk 不可达**：`fceux11_rust_sformat_validate`（`src/rust/crates/fceux11-core/src/sformat.rs:248-279`）逐条检查 `pos + size > bytes.len()` 即返回 -1，且用 `usize` 运算 → 结构非法的流在进入 C++ 之前就被拒绝。因此 chunk 1/2/3/31/4/5/0x10 的 `pos` 记账与校验一致，不会溢出。**chunk 6 是唯一的漏网路径。**

**可达性**：需要 `FCEUMOV_Mode(PLAY|RECORD|FINISHED)` 为真，即**在播放/录制电影期间**加载一个攻击者构造的 `.fcs` 存档（`FCEUSS_Load` → `FCEUSS_LoadFP`，`src/state.cpp:720/796`；Qt 的「载入存档」菜单可达）。同时攻击者可在 `.fcs` 中直接构造 type=6 的 chunk（Rust 的 `state_file_load` 只校验容器边界，不校验 chunk 内部结构）。

**说明**：`src/state.cpp:220-253` 的**文件路径**解析器 `ReadStateChunk` 目前**没有任何调用者**（全仓仅定义处一处匹配），属死代码；因此「文件路径」这条 SFORMAT 解析路径的第二条风险（`is->fseek(tsize, SEEK_CUR)` 超大偏移 → `EMUFILE_MEMORY::fseek` 的 `reserve(pos)`（`src/emufile.h:240-257`）→ `vec->resize(巨大)` 抛异常）**当前不可达**，仅作为未来若复活该函数时的隐患登记。

**修复**：chunk 6 也走 `deserializeSformatChunk`；并把 `ReadStateChunkFromBuffer` 的 `pos/end/tsize` 全部改为无符号 64 位，比较写成 `if (tsize > (uint64_t)(end - pos)) return false;`，`pos += (uint64_t)tsize` 后再判 `pos > (uint64_t)end`。

---

### B-04（Medium）旧 `.fcm` 电影：长度字段无上限

**代码证据**（`src/oldmovie.cpp`）：

```c
198		read32le(&framecount, fp);
200		read32le(&moviedatasize, fp);
...
231		try {
232			moviedata.resize(moviedatasize);
233		} catch (const std::bad_alloc&) {
...
238		fp->fread(std::span<std::byte>(reinterpret_cast<std::byte*>(moviedata.data()), moviedatasize));
...
248		md.records.resize(framecount);
```

**推演**：
- `moviedatasize` 是 `uint32`（`:58`），最大 `0xFFFFFFFF` → `moviedata.resize(4 GiB)`：成功则占用 4 GiB 物理内存（内存耗尽 DoS）；失败则被 `bad_alloc` 捕获（此处处理得当）。**但** `std::length_error`（请求长度超过 `max_size()`）**不被捕获** → 未捕获异常 → `std::terminate`。
- `framecount` 同样是 `uint32`，`md.records.resize(framecount)`（`:248`）**不在任何 try 之内** → `bad_alloc` 未捕获 → 进程终止。且 `MovieData::records` 每条含 4 组手柄 + zapper 字段（数十字节），`framecount = 0xFFFFFFFF` → 请求数百 GB → 必然 `bad_alloc` → 崩溃。
- 随后 `:253-264` 的解码循环按 `framecount` 迭代 → 即使不崩溃也是 CPU 挂起。
- 数据读取本身是安全的：`movie_readchar()`（`:100-107`）有 `frameptr >= moviedatasize` 边界检查，**不会越界读**。

**可达性**：`src/drivers/Qt/fceuWrapper.cpp:844` 在打开 `.fcm` 时调用 `convert_fcm`（文件对话框的 `.fcm` 过滤器存在，见 `src/drivers/Qt/lang/en_keep_allowlist.txt:69`）。

**修复**：`framecount` 与 `moviedatasize` 先按文件实际长度上限裁剪（如 `framecount ≤ 文件长度`），`resize` 统一用 `catch (const std::exception&)`。

---

### B-05（Medium）zip 大小字段的 64→32 位截断与 `int` 负值

**代码证据**：
- 截断点：`src/utils/unzip.cpp:1171-1172`
  ```c
  pfile_info->compressed_size   = (uLong)file_info64.compressed_size;
  pfile_info->uncompressed_size = (uLong)file_info64.uncompressed_size;
  ```
  （`unzGetCurrentFileInfo` 是 32 位包装，`:1139-1143`；zip64 的真实大小在 `file_info64` 里是 64 位。）
- 消费点一：`src/file.cpp:247-253`
  ```c
  247		unz_file_info ufo;
  248		unzGetCurrentFileInfo(tz,&ufo,0,0,0,0,0,0);
  249
  250		int size = ufo.uncompressed_size;
  251		EMUFILE_MEMORY* ms = new EMUFILE_MEMORY(size);
  253		unzReadCurrentFile(tz, reinterpret_cast<void*>(ms->buf()), ufo.uncompressed_size);
  ```
- 消费点二：`src/drivers/Qt/fceu_archive.cpp:223-237`（`std::make_unique<uint8_t[]>(fi.uncompressed_size)` + `EMUFILE_MEMORY(fi.uncompressed_size)`）。

**推演**：
- zip64 条目真实解压大小 > 4 GiB → 截断后的 `uncompressed_size` 可能是任意 32 位值；`int size = ...` 使 ≥ `0x80000000` 的值变为**负数** → `EMUFILE_MEMORY(size)` → 构造函数的 `size_t preallocate` 形参接收负 `int` → 变成巨大的 `size_t` → `vec->resize(巨大)` → 抛 `std::length_error`（> `max_size()`）或 `bad_alloc` → **未捕获** → 进程终止。
- 即使为正，`size` 可达 2 GiB → 直接分配 2 GiB 内存 → 内存耗尽 DoS。
- 注意：**写入长度与分配长度同源**（`unzReadCurrentFile` 的 `len` 与 `ms` 的容量都是同一个 `uncompressed_size`），且 `unzReadCurrentFile` 内部用 `avail_out`（`src/utils/unzip.cpp:1707-1722`）钳制输出 → **不会发生缓冲区溢出**；这与「截断导致写穿」的猜测不同，实质是「分配失败未兜底 + 内存耗尽」。
- 附带效应：截断会把一个真实 4 GiB+ 的条目读成一个小条目（内容错误，但不越界）。

**可达性**：`TryUnzip`（`src/file.cpp:196-265`）在 `FCEU_fopen` 的「非归档」分支被调用（`:314`）；其条目筛选（`:216-227`）要求归档内含 `.nes/.fds/.nsf/.unf/.nez/.unif` 条目 → 攻击者完全可控。`fceu_archive.cpp` 的路径同样对用户打开的 `.zip` 可达。

**修复**：`size_t size = ufo.uncompressed_size;`，并在分配前加 `if (size > 512ull*1024*1024) { /* 拒绝 */ }`；分配/构造处包 `try/catch`。

---

### B-06（Medium / 当前不适用）netplay `FetchFile()` 的长度下溢

**代码证据**（`src/netplay.cpp:164-207`）：

```c
190		len = FCEU_de32lsb((uint8*)cbuf);      // len: uLongf (uint32)
...
198		buf = (char *)FCEU_malloc(len);
199		uncompress((uint8*)buf, &len, (uint8*)cbuf + 4, clen - 4);
201		fwrite(buf, 1, len, fp);
```

**推演**：`clen` 来自对端（`remlen`，仅有 `> 500000` 的上限检查，`:172`）：
- `clen ∈ [0,3]` → `cbuf = FCEU_malloc(clen)`（0..3 字节堆块）→ `:190` 的 `FCEU_de32lsb(cbuf)` **越界读 4 字节**；
- `clen - 4` 在 `uLong` 域下溢为 ~4 GiB → `uncompress` 以该长度作源长度，从 `cbuf+4` 起**野读**并尝试解压 → 崩溃，或把解压出的堆内容写入临时文件（随后被 `FCEU_LoadGameCheats` 当 cheat 解析）。
- 另外 `uncompress()` 的返回值被忽略：失败时 `len` 的含义不确定，随后 `fwrite(buf,1,len,fp)` 仍按 `len` 写。

**可达性判定：当前不可达**。传输层已被打桩：`src/drivers/Qt/QtNetplay.cpp:33-49` 的 `qNetplay_SendData/qNetplay_RecvData` 全部返回 0；`FCEUnetplay` 只由 `FCEUI_NetplayStart`（`src/netplay.cpp:73`）置 1，而全仓无任何 UI/CLI 可达该函数（见 `docs/history/plans/FCEUX11-1.15_LTS-hotfix4-PLAN.md:70` 的官方定谳）；`src/drivers/Qt/fceuWrapper.cpp:383` 注明 `FCEUD_NetworkConnect` 已不可达；`src/archived/fceux-server/` 已归档且不参与构建（见 §4「已核查未发现」）。

因此该条登记为**代码缺陷存在、当前不可利用**（修复成本极低，建议顺手修）。

---

### B-07（Low）归档成员名 → `.ips` 路径拼接

**代码证据**：`src/file.cpp:387-389`
```c
387			FileBaseInfo fbi = DetermineFileBase(fileToOpen);
388			fceufp->logicalPath = fbi.filebasedirectory + fceufp->filename;
```
`fceufp->filename` 来自归档内的条目名（`src/drivers/Qt/fceu_archive.cpp:241` `fp->filename = filename;`，取自 zip 条目名，未做 basename 归一化）。随后 `src/file.cpp:394-395` 用 `logicalPath` 推导 `.ips` 文件名（`FCEU_MakeIpsFilename`，`:156-160`）并打开它。

**推演**：条目名 `../../evil.nes` → `logicalPath` 含 `..` → 尝试打开 `<ROM 目录>/../../evil.nes.ips` → 目录穿越式的**只读**打开；成功后其内容被当作 IPS 解析（可与 B-01 组合）。
**影响**：只读、无写；需要本地存在对应路径文件。级别 Low。

---

### B-08（Low）cheat 文件的指针算术越界

**代码证据**（`src/cheat.cpp:262-275`）：

```c
262		if(doc)
263		{
264			char *neo = &tbuf[4+2+2+1+1+1];
265			if(sscanf(tbuf, "%04x%*[:]%02x%*[:]%02x", &addr, &val, &compare) != 3)
...
267			FCEU_strlcpy(namebuf, sizeof(namebuf), neo);
```

**推演**：`neo` 是「按固定格式长度」算出的名字起点，未校验实际字符串长度。若该行短于 13 字节（例如 `"C:12"`），`neo` 指向 `linebuf` 数组**内部但已越过字符串 NUL** 的位置 → 读到**上一轮循环残留**的字节（`linebuf` 是 2048 字节的栈数组，跨行复用，未清零）→ 名字字段带入栈残留。
**为何不是内存破坏**：`neo` 的偏移 ≤ 13 < 2048 → 始终在 `linebuf` 数组内；`FCEU_strlcpy` 以 NUL 截断 → 最多读 128 字节且仍在数组内。属**同进程未初始化栈内容泄露**（Low），并会被 `FCEU_SaveGameCheats` 写回 cheat 文件。

**修复**：`linebuf` 每次循环 `memset(linebuf,0,sizeof(linebuf))`；并用分隔符实际位置替代固定偏移。

---

### B-09 / B-10 / B-11 / B-12

- **B-09**：`src/file.cpp:77` `FCEU_malloc(fp->size)` 的返回值在 `:152` 被 `new EMUFILE_MEMORY(buf, fp->size)` 复制后**从未 `FCEU_free`** → 每次装载带 `.ips` 的 ROM 泄漏一份 ROM 大小的内存。
- **B-10**：`src/crash_handler.cpp:294-325` `crash_dump_dir()` 优先取 `getenv("FCEUX11_CRASH_DIR")`，否则 `<base>\crashes`；`:327-359` `write_crash_dump()` 用 `MiniDumpWriteDump` 写**完整进程内存**的 minidump（含 `crash_log.txt` 摘要）。**仅环境变量可控，非不可信文件可控**；属本地信息泄露面。
- **B-11**：`src/drivers/Qt/log_sink.cpp:71-90`（`<base>/logs/fceux11_log.txt`）、`src/drivers/Qt/diagnostics_report.cpp:85-190`（版本、日志路径、崩溃目录、dump 计数）。**非不可信文件可控**。
- **B-12**：`src/rust/crates/fceux11-formats/src/cart.rs:91-93`
  ```rust
  let e = (h.rom_size >> 2) as u32;
  let m = ((h.rom_size & 0b11) as u32) * 2 + 1;
  ((1u32 << e).wrapping_mul(m)) >> 14
  ```
  `e` 取自头部 6 位 → 最大 63 → `1u32 << 63` 在 **debug 构建触发 Rust 移位溢出 panic**（DoS），release 构建被掩码为 `1 << 31`。掩码后的结果经 `>> 14` 得 ≤ `0x20000`（131072 bank），随后在 `src/rust/crates/fceux11-formats/src/ines.rs:1053-1056` 被**文件长度检查**挡住：
  ```rust
  let prg_raw_bytes = (prg_raw_units as usize) << 14;
  if offset + prg_raw_bytes > file_len { return false; }
  ```
  （`usize` 64 位运算，无回绕）→ 小文件无法声明大尺寸 → **CVE-2026-136919 判定「不适用」成立**（C++ 侧另有钳制：`src/ines_load.cpp:217-224` 的 `prg_copy_bytes = min(prg_file_bytes, cart.prg_size)`，`:252-254` 的 CHR 同理 → 拷贝长度不会超过源缓冲）。

---

### 对「已判定不适用」两条结论的独立复核

**CVE-2026-136918（UNIF MAPR）——判定「不适用」成立。**
`src/rust/crates/fceux11-formats/src/unif.rs:1067-1074`：
```rust
} else if chunk_id == b"MAPR" {
    if chunk_len > 0 {
        result.board_name = unsafe { file_data.add(offset) } as *const c_char;
        let null_pos = chunk_data.iter().position(|&b| b == 0).unwrap_or(chunk_len);
        result.board_name_len = null_pos as u32;
    }
}
```
`board_name_len` 被**硬性限制在 chunk 长度内**（无 NUL 时取 `chunk_len`）→ C++ 侧 `src/unif_load.cpp:226-237`：
```c
227			boardname = (uint8*)FCEU_malloc(cart.board_name_len + 1);
229				memcpy(boardname, cart.board_name, cart.board_name_len);
230				boardname[cart.board_name_len] = 0;
```
拷贝长度 = 分配长度 - 1，且源指针落在文件缓冲内（chunk 已被边界校验）→ **无越界写**。故该 CVE 在本快照**不适用**（Rust 侧边界硬失败 + C++ 侧长度自洽）。

**CVE-2026-136919（NES2 指数倍率）——判定「不适用」成立**（详见 B-12）。唯一残留是 debug 构建的移位 panic（B-12，Low）。

---

## 4) 已核查未发现清单（含所查位置与排除理由）

| 位置 | 结论 | 排除理由 |
|---|---|---|
| `src/file.cpp:106-130` IPS 扩容路径 | 「offset+size 溢出」不成立 | offset 24 位 + size 16 位，和 ≤ `0x100FFFE`，uint32 不溢出 |
| `src/file.cpp:118/137` `FCEU_realloc` 返回值 | 不构成缺陷 | `src/utils/memory.cpp:122-135`：失败即 `FCEU_abort()`，不会返回 NULL 被解引用 |
| `src/file.cpp:77` `FCEU_malloc` 返回值 | 同上 | `src/utils/memory.cpp:95-100`：失败即 abort |
| `src/utils/memory.h/.cpp` 内存封装 | 已核查未发现 | `FCEU_malloc/gmalloc/amalloc` 失败均 abort；`FCEU_realloc` 失败 abort；`FCEU_abort` 走 `FCEU_PrintError` + `abort()` |
| `src/emufile.h/.cpp` | 已核查未发现 | `EMUFILE_MEMORY` 全部用 `std::vector<std::byte>` 承载，长度与 `len` 同步；`fread/fwrite` 走 `std::span` 且按实际读/写字节数返回（`src/emufile.h:328-344`）；`buf()` 在 `size()==0` 时 `reserve(1)` |
| `src/ines_load.cpp` iNES 装载 | 已核查未发现 | PRG/CHR 分配用 `cart.prg_size`/`cart.chr_size`，拷贝用 `min(声明字节, 缓冲大小)`（`:217-232`、`:252-255`）；trainer 固定 512 字节（`:274-278`） |
| `src/ines.cpp` / `ines_init.cpp` / `ines_gi.cpp` / `ines_save.cpp` | 已核查未发现 | 头部解析已下沉 Rust；`ines_init.cpp:74-90` 的 CHR-RAM 有 8 KiB 补齐（V10 修复在位）；`ines_gi/ines_save` 只做电池存档的定长读写 |
| `src/unif.cpp` / `src/unif_load.cpp` | 已核查未发现 | 板名拷贝长度自洽（见上）；`sboardname` 悬空（N1）已在 `src/unif_load.cpp:82`、`:91` 修复；PRG/CHR 分配用 `uppow2(size)` ≥ 拷贝长度（`:202-224`） |
| `src/fds.cpp` | 已核查未发现 | `TotalSides` 由 Rust 钳制到 `[1,8]`（`src/rust/crates/fceux11-formats/src/fds.rs:211-223`），与 `diskdata[8]/diskdatao[8]`（`src/fds.cpp:55`）容量一致；每面固定 65500 字节读写 |
| `src/fds_sound.cpp` | 已核查未发现 | 写处理仅注册在 `$4080-$408A`（`:230`），故 `A-0x4080 ≤ 0xA < 0xB`，`SPSG[A]`（`:112`）不越界；`amplitude[(A&0xF)>>2]` 仅在 `A∈{0,4}` 分支 → 下标 ≤ 1 |
| `src/nsf.cpp` / `nsf_load.cpp` / `nsf_runtime.cpp` | 已核查未发现 | Rust 侧要求 `file_len ≥ 0x80`（`src/rust/crates/fceux11-formats/src/nsf.rs:411`）→ `memcpy(&NSFHeader, file_data, 0x80)` 安全；`max_bank` 由 `uppow2((nsf_size + (load_addr&0xfff) + 4095)/4096)` 推出，保证 `max_bank*4096 ≥ nsf_size + (load_addr&0xfff)`（`src/rust/crates/fceux11-formats/src/nsf.rs:140-142`）→ `src/nsf_load.cpp:44-51` 的分配与拷贝一致 |
| `src/gba_load.cpp` | 已核查未发现（委托 Rust） | C++ 侧只做 192 字节的固定值探测（`:603-617`，读满 `kHeaderProbeBytes` 才继续）与 Rust 装载调用；存档/电池走 Rust 的定长接口 |
| `src/state.cpp:220-253` `ReadStateChunk`（文件路径） | 当前不可达 | 全仓无调用者（死代码）；其 `is->fseek(tsize, SEEK_CUR)` 超大偏移隐患随之不可达 |
| `src/state.cpp:914-986` `AddExState` | 已核查未发现 | `desc` 拷贝长度用 `strlen(desc)+1` 精确分配（`:958-967`），短标签按实际长度拷贝（`:932-935`）；`SFMDATA[SFEXINDEX]` 写入前 `SFEXINDEX ≤ SFMDATA_SIZE-1` 恒成立 |
| `src/state.cpp:649-668` chunk 8 | 已核查（已修复） | 只接受 `65536` 与 `65544` 两种长度，其余报错并拒绝（hotfix1 P0-6 在位） |
| `src/movie_fm2.cpp` | 已核查未发现 | 实时 FM2 解析已下沉 Rust（`fceux11_rust_movie_load_fm2`）；C++ 的 `MovieData::installValue`（`:275-340`）为**死代码**（其注释 `:257-273` 自述），其中的 base64/hex 长度契约已由 `src/utils/xstring.cpp` 保证 |
| `src/movie_io.cpp:189-206` `loadSaveramFrom` | 已核查未发现 | `int len = ms.read32le()` 可能为负，但 `:199` 的 `buflen != (size_t)len` 比较会先行拒绝（负值转 `size_t` 必为巨大值），随后的 `fread` 不可达 |
| `src/movie_playback.cpp` / `movie_record.cpp` | 已核查未发现 | 无直接的长度驱动分配；`MovieData::truncateAt` 已钳制负帧号（`src/movie_fm2.cpp:252-254`） |
| `src/oldmovie.cpp:100-107` `movie_readchar` | 已核查未发现 | 有 `frameptr >= moviedatasize` 边界检查，解码循环不越界读（问题在分配侧，见 B-04） |
| `src/core_state.cpp` | 已核查未发现 | 纯全局状态访问器门面（`static_cast` + 引用返回），无解析、无长度处理 |
| `src/cheat.cpp` | 已核查未发现（除 B-08） | `DecodeGG/DecodePAR` 已下沉 Rust（`:449-460`）；`FCEU_LoadGameCheats` 的 `fgets` 缓冲为 2048 且 `sscanf` 有返回值校验 |
| `src/config.cpp` | 已核查未发现 | 该文件只是 `FCEUI_GetAboutString()` 的版本串，无配置解析逻辑（真正的配置在 `src/drivers/Qt/config.cpp` 与 `src/drivers/common/configSys.cpp`） |
| `src/drivers/common/config.cpp` | **不参与构建** | 全仓 `CMakeLists.txt` 均未引用该文件（构建列表含 `configSys.cpp`，不含 `config.cpp`）；`src/movie_fm2.cpp:260-262` 亦自述其不在构建列表内 |
| `src/drivers/common/configSys.cpp:684-736` | 已核查未发现 | `getline(buf, sizeof(buf))` 受 4096 限制；`line.substr` 均在 `std::string` 域内；无 `strcpy`/`sprintf` |
| `src/drivers/Qt/config.cpp:394-418` `LoadCPalette` | 已核查未发现 | `fread(tmpp,1,192,fp)` 写入 `uint8 tmpp[192]`，且要求读满 192 才继续 |
| `src/palette.cpp:297-313` `SetUserPalette` | 已核查未发现 | 目标 `pal palette_user[64*8]`（`:53`）；唯一文件输入调用方传 `result/3 = 64`（`src/drivers/Qt/config.cpp:415`）→ 拷贝 192 字节 |
| `src/utils/unzip.cpp` | 已核查未发现（写入侧） | `unzReadCurrentFile` 用 `avail_out` 钳制输出（`:1707-1722`），不会写穿目标缓冲；问题只在**大小字段的截断/负值**（B-05） |
| `src/utils/ioapi.cpp` | 已核查未发现 | 纯 zlib I/O 回调，`fopen` 路径原样传递，无拼接/拼接型注入 |
| `src/utils/xstring.cpp` | 已核查未发现 | `Base64StringToBytesLength`（`:320-328`）与 `StringToBytes`（`:332-361`）的写长受 `len` 限制且与 padding 一致；hex 分支已修上游 #857（`:363-395`，`amt = min(len, (size-2)/2)`） |
| `src/utils/safe_string.h` | 已核查未发现 | `FCEU_strlcpy` 保证 NUL 终止；`safe_strcat` 在 `dstLen >= dstSize-1` 时直接返回；`safe_format` 用 `snprintf` |
| `src/netplay.cpp` | **当前不可达**（B-06 另记） | 传输层被 `src/drivers/Qt/QtNetplay.cpp:33-49` 打桩为恒返回 0；`FCEUI_NetplayStart` 无 UI/CLI 可达路径；`FCEUD_NetworkConnect` 不可达（`src/drivers/Qt/fceuWrapper.cpp:383`） |
| `src/archived/fceux-server/server.cpp` | **不参与构建** | 全仓 `CMakeLists.txt` 无引用；`src/archived/` 整体归档。对照 CVE-2024-32258（该 server 的缓冲区问题）→ **本快照不适用**（代码不在产物中） |
| `src/crash_handler.cpp` | 已核查未发现（文件输入不可达） | 写盘路径完全由环境变量 / 基目录决定（`:294-325`），与被打开的文件无关；`open_unique_dump` 使用「存在即换序号」的命名，避免覆盖 |
| `src/drivers/Qt/log_sink.cpp` / `diagnostics_report.cpp` | 已核查未发现（文件输入不可达） | 只写本机路径与计数（B-11） |
| `src/mapper_rust_exec.cpp:441-448` `FCEUX11_TEST_MAPPER_INIT_FAIL` | **不可由不可信文件触发** | 仅读取环境变量；语义是「让某号 mapper 的 init 报失败」，改变的是装载成功与否，**不改变内存安全语义**；攻击者需控制进程环境变量 |
| `src/drivers/Qt/main.cpp:401-410` `FCEUX11_TEST_CRASH` | **不可由不可信文件触发** | 仅环境变量；主动抛不可继续异常以验证崩溃转储链路 |
| `src/crash_handler.cpp:300` `FCEUX11_CRASH_DIR` | **不可由不可信文件触发** | 仅环境变量；决定 dump 落盘目录（B-10） |
| 其余环境变量探针（`FCEUX11_FETCH_PROBE` `src/bus.cpp:99`、`src/x6502.cpp:807`；`FCEUX11_BUSDB` `src/bus.cpp:297`；`FCEUX11_INTLEDGER` `src/x6502.cpp:580/588`；`FCEUX11_TRACE` `src/headless_trace.cpp:120`；`FCEUX11_OPENDECAY_PROBE` `src/ppu.cpp:376`；`FCEUX11_OAMBUS_PROBE` `src/ppu.cpp:630/638`；`FCEUX11_AUDIO_TRACE` `src/drivers/Qt/sdl-sound.cpp:829`、`src/drivers/Qt/audio_probe_gate.cpp:34`；`FCEUX11_TEST_AUDIO_OPEN_DELAY_MS` / `FCEUX11_TEST_AUDIO_STALL` `src/drivers/Qt/sdl-sound.cpp:333/357`） | **均不可由不可信文件触发** | 全部为 `getenv` 读取的诊断开关，只影响日志/时序/统计，不放宽任何长度检查或边界判断 |

---

## 5) 覆盖文件清单

**已逐文件深读（含代码引用与可达性推演）**
`src/file.cpp` · `src/state.cpp`（SFORMAT 两条路径、`AddExState`、chunk 分发）· `src/movie_fm2.cpp` · `src/movie_io.cpp` · `src/movie_playback.cpp` · `src/oldmovie.cpp` · `src/cheat.cpp` · `src/ines_load.cpp` · `src/ines_init.cpp` · `src/unif_load.cpp` · `src/fds.cpp` · `src/fds_sound.cpp` · `src/nsf_load.cpp` · `src/gba_load.cpp` · `src/netplay.cpp` · `src/crash_handler.cpp` · `src/utils/memory.h` · `src/utils/memory.cpp` · `src/utils/xstring.cpp` · `src/utils/safe_string.h` · `src/emufile.h` · `src/palette.cpp` · `src/config.cpp` · `src/core_state.cpp` · `src/drivers/Qt/config.cpp` · `src/drivers/Qt/fceu_archive.cpp` · `src/drivers/Qt/Netplay.cpp`（`QtNetplay.cpp`）· `src/drivers/Qt/log_sink.cpp` · `src/drivers/Qt/diagnostics_report.cpp` · `src/drivers/Qt/main.cpp` · `src/mapper_rust_exec.cpp` · `src/drivers/common/configSys.cpp`

**已 grep 级核查 + 关键片段精读**
`src/ines.cpp` · `src/ines_gi.cpp` · `src/ines_save.cpp` · `src/unif.cpp` · `src/nsf.cpp` · `src/nsf_runtime.cpp` · `src/movie_record.cpp` · `src/movie.cpp` · `src/emufile.cpp` · `src/utils/unzip.cpp`（`unzGetCurrentFileInfo`/`unzReadCurrentFile`）· `src/utils/ioapi.cpp` · `src/drivers/common/config.cpp`（不参与构建）· `src/archived/fceux-server/server.cpp`（不参与构建）· `src/CMakeLists.txt`（构建面判定）· `src/drivers/Qt/fceuWrapper.cpp`（`.fcm` 可达点）

**作为跨语言边界证据引用（本体属 rust-ffi 线）**
`src/rust/crates/fceux11-formats/src/unif.rs` · `…/ines.rs` · `…/cart.rs` · `…/nsf.rs` · `…/fds.rs` · `src/rust/crates/fceux11-core/src/sformat.rs`

---

## 6) 修复优先级建议

1. **B-01**（High）：IPS RLE 循环改写为定长 `for`；同批修 B-02（EOF 检查）与 B-09（释放 `buf`）。
2. **B-03**（Medium）：chunk 6 补 `sformat_validate`；`ReadStateChunkFromBuffer` 的位置记账全面无符号化。
3. **B-04 / B-05**（Medium）：长度字段一律先按文件实际长度裁剪，分配点统一异常兜底。
4. **B-06 / B-07 / B-08**（Low～Medium）：净做纵深防御（长度下溢检查、成员名 basename 化、cheat 行缓冲清零）。
5. **B-12**（Low）：`checked_shl` 或把 `e` 钳到 31。
