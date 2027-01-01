# C 线安全审计报告：Qt GUI / 驱动 / 归档 / 媒体

- 审计对象：FCEUX11 快照 `D:\Desktop\FCEUX11-main`（与上游 Laffinty/FCEUX11 commit `2e24cb15c77b` 一致）
- 审计线：Qt GUI / 驱动 / 归档 / 媒体（共享任务 task-3）
- 审计方式：**纯静态分析**（只读 `read`/`grep`/`glob` 与只读 PowerShell）。未编译、未运行仓库内任何程序/脚本/测试、未修改任何产品文件；本报告文件是唯一写入物。
- 行号来源：均为本次实读文件的实际行号；未能确证之处标注「待验证」。

---

## 1. 范围与方法

### 1.1 覆盖范围

| 分区 | 文件 |
|---|---|
| 归档/压缩 | `src/drivers/Qt/fceu_archive.cpp`、`src/utils/unzip.cpp`、`src/utils/ioapi.cpp`、`src/CMakeLists.txt`（zlib/libarchive 依赖形态）、`vcpkg.json` |
| 媒体 | `src/drivers/Qt/AviRecord.cpp`、`AviVideoCodec.cpp`、`AviAudioCodec.cpp`、`AviOptionsDialog.cpp`、`AviRiffViewer.cpp`、`src/drivers/Qt/avi/avi-utils.cpp`、`avi/gwavi.cpp`、`avi/gwavi.h`、`avi/fileio.cpp`、`src/wave.cpp`、`src/sound.cpp` |
| 文件与配置 | `src/drivers/Qt/ConsoleFile.cpp`、`ConsoleRecentRom.cpp`、`ConfigStore.h`、`src/drivers/Qt/config.cpp`、`src/drivers/common/config.cpp`、`src/drivers/common/configSys.cpp` |
| 进程/网络/系统 | `src/drivers/Qt/QtNetplay.cpp`、`src/drivers/Qt/main.cpp`、`HelpPages.cpp`、`AboutWindow.cpp`、`ConsoleUtilities.cpp`、`src/drivers/common/os_utils.cpp`（调用面 grep） |
| 调试器/查看器 | `ConsoleDebugger.cpp`、`HexEditor.cpp`、`RamSearch.cpp`、`RamWatch.cpp`、`CodeDataLogger.cpp`、`TraceLogger.cpp`、`iNesHeaderEditor.cpp`、`ppuViewer*.cpp`、`NameTableViewer.cpp`、`StateRecorderConf.cpp`、`SymbolicDebug.cpp`、`TasEditor/**`（含 `taseditor_project.cpp`、`history.cpp`、`splicer.cpp`、`TasEditorWindow.cpp`） |
| 隐私/本地数据 | `src/drivers/Qt/log_sink.cpp`、`diagnostics_report.cpp`、`MsgLogViewer.cpp`、`SplashScreen.cpp`、`src/drivers/Qt/input/**`、`src/input/**`（24 文件） |
| 资源与本地化 | `resources.qrc`、`assets/i18n/*.qm`、`src/drivers/Qt/lang/*.ts`、`icons/**`、`web/**` |
| 线程安全 | `ConsoleWindow.cpp`、`fceuWrapper.cpp`/`.h`、`ConsoleEmulatorThread.cpp`、`common/nes_shm.h` |

### 1.2 方法

1. 先做**危险 API 面扫描**（`QProcess`/`ShellExecute`/`CreateProcess`/`system()`/`popen`/`QDesktopServices::openUrl`/`QSettings`/`RegOpenKey`/`strcpy`/`sprintf`/`memcpy`/`malloc`），确定全仓是否存在外部进程创建面与命令注入面。
2. 对**不可信输入解析点**逐文件实读：ZIP/7z 归档成员、AVI/RIFF chunk、FM2/FM3 TAS 工程、iNES 头。
3. 对每个解析点核对三项：**长度字段来源**（是否完全由文件控制）、**写入目标缓冲区的容量**（是否与声明长度一致）、**该数据是否被用于后续文件操作**（路径穿越/任意写）。
4. 交叉验证：凡结论依赖调用方缓冲区的，回读调用方确认缓冲区实际大小；凡结论依赖外部库行为的，读取仓内自带副本源码或构建脚本（`src/CMakeLists.txt`、`vcpkg.json`）确认版本来源。

---

## 2. 发现表

| ID | 标题 | 级别 | 置信度 | file:line | 前提 | 影响 | 修复 |
|---|---|---|---|---|---|---|---|
| C-01 | AVI RIFF 递归嵌套导致栈缓冲区溢出（`indent[256]` 被 `memset` 写越界） | 高 | 高 | `src/drivers/Qt/avi/gwavi.cpp:821,824-825,870`；`src/drivers/Qt/avi/gwavi.cpp:922,925-926` | 用户用「AVI RIFF Viewer」打开攻击者构造的 `.avi` | 栈越界写（可控长度与内容），可致进程崩溃，进一步具备内存破坏/控制流劫持条件 | `indent` 改为 `char indent[256]` + 写入前 clamp `lvl*3 < sizeof(indent)`；或直接删除未使用的 `indent`（仅用于已注释的 printf） |
| C-02 | `getFileBaseName()` 无长度上限地写入调用方固定缓冲 → 栈溢出 | 高 | 高 | `src/drivers/Qt/ConsoleUtilities.cpp:136-140`；调用方 `src/drivers/Qt/fceu_archive.cpp:387-389`、`src/drivers/Qt/input.cpp:2492,2540`、`src/drivers/Qt/ConsoleRecording.cpp:184,296,386`、`src/drivers/Qt/HexEditor.cpp:700`、`src/drivers/Qt/TasEditor/TasEditorWindow.cpp:1772,1918,2200,2319,2587` | 打开文件名（basename）超过 512 字节的 ROM，或**归档内成员名**（libarchive 提供的路径长度不受限） | 栈缓冲区溢出（写长度 = 攻击者控制的文件名长度） | `getFileBaseName` 改为返回 `std::string`/`std::span`，或引入 `size_t` 容量参数并用 `FCEU_strlcpy` 语义截断；所有调用方改用 `std::string` |
| C-03 | minizip 成员名缓冲区不保证 NUL 结尾 → 栈越界读（info 泄露 / 崩溃） | 中高 | 高 | `src/utils/unzip.cpp:971-986`（`uSizeRead = fileNameBufferSize`，非 NUL 结尾）；`src/drivers/Qt/fceu_archive.cpp:61,77,79`、`:184,198,202,241` | ZIP 内成员名长度 ≥ 512（`char filename[512]`） | `std::string::assign(filename)` / `strcmp` 越过栈缓冲区读取 → 崩溃或泄露栈内容进 UI | 调用侧把缓冲区放大并显式截断：读入后 `filename[sizeof(filename)-1]=0`；更稳妥：在 `unzip.cpp` 内补 NUL 终止（并把该 minizip 副本同步到 minizip-ng） |
| C-04 | RIFF Viewer 对短 chunk 按固定偏移读取 → 堆越界读 | 中 | 中高 | `src/drivers/Qt/AviRiffViewer.cpp:508-512,519-621`（`avih`）、`:626-776`（`strh`）、`:781-946`（`strf`）、`:962-990`（info tag） | 恶意 AVI 中 `avih`/`strh`/`strf` chunk 声明长度 < 62 | 堆越界读（最多 ~56 字节）→ 崩溃或把堆内容显示到 UI | 读前检查 `item->getSize() >= 所需最小长度`，不足则跳过该 chunk 的字段解析 |
| C-05 | 归档成员解压大小无上限 → zip bomb / 内存耗尽 DoS | 中 | 高 | `src/drivers/Qt/fceu_archive.cpp:223,231`（`fi.uncompressed_size` 直接分配）、`:335`（`fileSize`） | 打开高压缩比或声明超大尺寸的归档 | 单次分配数 GB，进程内存耗尽/崩溃 | 增加成员数与解压总字节上限（例如 64 MB / 4096 项），超限直接拒绝 |
| C-06 | `libarchive_OpenArchive` 将 64 位 entry size 截断为 `int` | 中低 | 中 | `src/drivers/Qt/fceu_archive.cpp:263,309,335` | 归档成员声明 size > 2 GB 或为负（稀疏项） | 尺寸截断/负值导致大小语义错乱（当前因 `EMUFILE_MEMORY::fwrite` 会自动扩容而未直接溢出，但 `fp->size` 与实际内容不符） | 改用 `int64_t`，并在 > 阈值时拒绝 |
| C-07 | 配置文件默认落在可执行文件目录（portable）且包含最近 ROM 绝对路径 | 中低 | 高 | `src/drivers/Qt/config.cpp:447-496`（`GetBaseDirectory`）、`:782-790`；`src/drivers/Qt/ConsoleRecentRom.cpp:184-198`；`src/drivers/common/configSys.cpp:660,751` | 程序放在共享目录 / 公共下载目录 / 便携解压目录 | ① 任何本地用户可读走用户 ROM 的**完整绝对路径**（含用户名目录结构）；② 可写该文件者能改写程序行为（配置劫持，如 `SDL.AutoOpenDebugger`、`SDL.HelpFilePath`、热键、存档路径） | 配置改存 `QStandardPaths::AppConfigLocation`；最近列表只存 basename + 相对路径；目录/文件用受限 ACL；读取配置时对未知键与危险键做白名单过滤 |
| C-08 | 诊断报告内嵌绝对路径与基目录（易被用户粘贴到公开渠道） | 低 | 高 | `src/drivers/Qt/diagnostics_report.cpp:88-95,112-119,142` | 用户复制诊断信息发到论坛/issue | 泄露用户名目录、ROM 所在路径、日志/崩溃转储位置 | 报告中对路径做脱敏（仅保留文件名与父目录末级），或提供“匿名模式”开关 |
| C-09 | 日志回退路径为全局可写目录 `C:\Windows\Temp` | 低 | 中 | `src/drivers/Qt/log_sink.cpp:46-60,82-85,128` | `TEMP`/`TMP` 未设置且 base 目录为空 | 日志文件可被预置/链接劫持（符号链接或占位），内容被篡改或读取 | 回退改用 `QStandardPaths::TempLocation`/用户私有目录；打开日志时用 `O_EXCL`/拒绝已存在的链接 |
| C-10 | 数据子目录以 755 创建（世界可读/可进入） | 低 | 中 | `src/drivers/Qt/config.cpp:424-438`（`CreateDirs`，`chmod(dir,755)`） | 非 Windows 平台 / POSIX 构建 | 存档、作弊码、录像、输入映射对同机其他用户可读 | 改为 0700（目录）/0600（文件） |
| C-11 | 配置文件解析对缺 `=` 行未做健壮性校验 | 低 | 中（待验证） | `src/drivers/common/configSys.cpp:698-716`（`eqPos` 可能为 `npos`） | 手工编辑或被篡改的配置文件 | 解析结果异常（当前表现为键名异常，非内存破坏） | 显式判 `eqPos == std::string::npos` 并跳过该行 |
| C-12 | `replaceSymbols()` 对指针参数取 `sizeof(str)` | 低 | 高 | `src/drivers/Qt/SymbolicDebug.cpp:70,82` | 任何反汇编带符号显示 | 仅截断到 7 字节（显示错误），**无溢出** | 改为传入容量参数 |
| C-13 | RIFF Viewer 回调对空 `itemStack` 取 `back()` | 低 | 低（待验证） | `src/drivers/Qt/AviRiffViewer.cpp:438,447,463` | 回调序列失衡（RIFF/LIST 嵌套异常） | `std::vector::back()` 空容器 UB | 每次 `back()` 前判空 |
| C-14 | FM3 工程文件中的指针/偏移由文件决定并驱动子模块跳转解析 | 低 | 中 | `src/drivers/Qt/TasEditor/taseditor_project.cpp:347-391`（`numberOfPointers`、`dataOffset`） | 打开恶意 `.fm3` | 已被下游 `load(&ifs, offset)` 的边界检查大部分覆盖（见 §4 中 `history.cpp` 分析），残余风险低 | 对 `dataOffset` 做「必须 < 文件长度且与各模块签名匹配」的双重校验 |

> 说明：未发现任何 **命令注入 / 任意进程创建 / 持久化后门** 面——全仓 grep `QProcess|ShellExecute|CreateProcess|system(|popen|WinExec` 在 `src/` 下**零命中**（见 §4）。

---

## 3. 证据链与可达性

### C-01（高）AVI RIFF 嵌套栈溢出

`src/drivers/Qt/avi/gwavi.cpp:816-825`：

```c
unsigned int gwavi_t::readList(int lvl)
{
	...
	char indent[256];
	memset( indent, ' ', lvl*3);   // ← lvl 无上限
	indent[lvl*3] = 0;              // ← 越界写
```

`readList` 通过 `readList(lvl+1)` 递归（`gwavi.cpp:870`），嵌套深度完全由文件里连续嵌套的 `LIST` 块决定；`readChunk` 同样持有 `char indent[256]` 并以 `lvl+1` 写入（`gwavi.cpp:922,925-926`）。当嵌套层数 ≥ 86（`86*3 = 258 > 256`）时，`memset` 越过 `indent` 末尾写入栈上相邻变量（返回地址等）。

**可达性**：`AviRiffViewerDialog::openFile()`（`AviRiffViewer.cpp:345-388`）→ `avi->riffwalk()`（`gwavi.cpp:720`）→ `readChunk`/`readList`。入口是「Tools/AVI RIFF Viewer → Open AVI File」，用户主动选择一个 `.avi` 即触发。`indent` 目前仅用于已注释掉的 printf，属纯粹的死代码——**删掉即可根治**。

### C-02（高）`getFileBaseName` 无界写入

`src/drivers/Qt/ConsoleUtilities.cpp:111-155`：

```c
int getFileBaseName( const char *filepath, char *base, char *suffix )
{
	...
	i = j;
	j=0;
	while ( filepath[i] != 0 )
	{
		base[j] = filepath[i]; i++; j++;   // ← 无容量检查
	}
	base[j] = 0;
```

函数签名不带容量参数（`ConsoleUtilities.h:34`），而**全部 20 处调用点**都传入固定 512 字节栈缓冲：`fceu_archive.cpp:387`（`char base[512], suffix[128]`）、`input.cpp:2492/2540`、`ConsoleRecording.cpp:184/296/386`、`HexEditor.cpp:700`、`TasEditorWindow.cpp:1772/1918/2200/2319/2587/2601`、`AviRecord.cpp:339`。

**两条可达路径**：
1. `fceu_archive.cpp:385-399`：遍历 `asr.files[i].name`，该 name 来自 `libarchive_ScanArchive`（`fceu_archive.cpp:144-148`，`archive_entry_pathname()`，长度**不受 512 限制**）或 minizip 的 `filename[512]`。⇒ **打开一个含超长成员名的 ZIP/7z 即可栈溢出**。
2. 直接打开 basename 超过 512 字节的 ROM 文件（Windows 长路径可达 32 KB）。

两条路径都经由 `fceWrapper_OpenArchive` / `fceWrapper_ScanArchive`，是「打开压缩包」这一常规用户动作。

### C-03（中高）minizip 成员名不保证 NUL 结尾

`src/utils/unzip.cpp:971-986`（minizip 1.1 原始逻辑）：

```c
if (file_info.size_filename<fileNameBufferSize)
{
	*(szFileName+file_info.size_filename)='\0';
	uSizeRead = file_info.size_filename;
}
else
	uSizeRead = fileNameBufferSize;      // ← 读满缓冲区，且不写 NUL
```

调用侧 `src/drivers/Qt/fceu_archive.cpp:61,77-79`：

```c
char filename[512];
unzGetCurrentFileInfo( zf, &fi, filename, sizeof(filename), NULL, 0, NULL, 0 );
item.name.assign( filename );      // ← strlen 越界读
```

当 ZIP 成员名 ≥ 512 字节时，缓冲区被填满且无终止符，`std::string::assign(const char*)` 会继续向栈上读取直到遇到 0 字节；`fceu_archive.cpp:202` 的 `strcmp(searchFile->c_str(), filename)` 同样越界读。

**关于 CVE-2018-25032**：该 CVE 针对 **zlib 1.2.11 的 inflate 实现**。本仓 `src/CMakeLists.txt:29,145-149` 使用 `find_package(ZLIB REQUIRED)` 的**外部 zlib**（vcpkg 拉取，`vcpkg.json:28`），仓内**没有 zlib 克隆**；`src/utils/unzip.cpp:75` 亦是 `#include "zlib.h"` 而非自带副本。因此该 CVE **不适用于本仓自带代码**（结论：*不适用*），但前提是构建时 zlib 版本足够新——**待验证**：需核对 CI/发布包中实际链接的 zlib 版本。

### C-04（中）RIFF 短 chunk 堆越界读

`src/drivers/Qt/AviRiffViewer.cpp:506-512`：

```c
if ( strcmp( item->getFourcc(), "avih" ) == 0 )
{
	data.malloc( item->getSize()+8 );                 // 长度来自文件
	avi->getChunkData( item->filePos(), data.buf, item->getSize()+8 );
	snprintf( stmp, sizeof(stmp), "%c%c%c%c", data.buf[0], ... );
	...
	snprintf( stmp, sizeof(stmp), "%u", data.readU32(60) );   // ← 读 offset 60..63
```

`gwavi_dataBuffer::malloc`（`gwavi.cpp:1352-1357`）只是 `new unsigned char[s]`，**无最小尺寸保证**。当 `avih` chunk 声明长度为 0 时，缓冲区仅 8 字节，而代码固定读取到 offset 63（`avih`）、`strh` 到 offset 62、`strf` 到 offset 44 ⇒ 堆越界读最多 ~56 字节，读取内容还会经 `tr(stmp)` 显示到 UI。

### C-05 / C-06（中/中低）归档解压资源耗尽与尺寸截断

- `fceu_archive.cpp:223`：`tmpMem = std::make_unique<uint8_t[]>(fi.uncompressed_size);` —— `uncompressed_size` 直接来自 ZIP 中央目录，攻击者可声明 4 GB（`make_unique` 会实际分配并清零）；`fceu_archive.cpp:231` 又额外分配一份 `EMUFILE_MEMORY` ⇒ 一次打开即可申请 2×声明大小。
- `fceu_archive.cpp:335`：`EMUFILE_MEMORY* ms = new EMUFILE_MEMORY(fileSize);`（`fileSize` 为 `int`，见 `fceu_archive.cpp:263,309`）。
- **归档条目名是否被用于后续文件操作**：核查结论为 **否** —— 两条后端都只把条目名用于「匹配 / 展示 / 存入 `GameInfo->filename`」，**没有任何把条目名拼进落盘路径的落盘解包逻辑**（无 `archive_write`、无 `fopen(条目名)`）。因此 **无 ZIP 路径穿越（Zip Slip）**。条目名唯一的下游风险即 C-02（进入 `getFileBaseName`）。

### C-07（中低）配置落盘位置与最近文件隐私

- `src/drivers/Qt/config.cpp:447-496`：Windows 下 `GetBaseDirectory` 默认取**可执行文件所在目录**（`GetModuleFileNameA`），即「portable 模式」；可用 `FCEUX_HOME`/`FCEUX_CONFIG_DIR` 覆盖。
- `src/drivers/Qt/ConsoleRecentRom.cpp:184-198`：`SDL.RecentRom00..09` 写入 **完整 ROM 绝对路径**（`addRecentRom` 传入的 `rom` 即完整路径）。
- `src/drivers/common/configSys.cpp:660,751`：配置文件名固定为 `_dir + "/" + cfgFile`，与基目录同处。
⇒ 部署在公共目录时，他人可直接读到用户 ROM 的完整路径（含用户目录名）；能写该文件者可改写热键、`SDL.HelpFilePath`（后续被 `HtmlHelp` 打开，见 `HelpPages.cpp:97`）、`SDL.AutoOpenDebugger` 等行为。

### 外部 URL / 进程创建面（核查结论：安全）

- 全仓 `src/` 下 grep `QProcess|ShellExecute|CreateProcess|system(|popen|WinExec` → **零命中**。
- 唯一的「外部打开」调用共 6 处，全部是 `QDesktopServices::openUrl`：
  - `ConsoleHotKeys.cpp:168` → `https://fceux.com/web/help/fceux.html`（常量 https）
  - `TasEditor/TasEditorWindow.cpp:2785` → `https://fceux.com/web/help/taseditor/Title.html`（常量 https）
  - `ConsoleHotKeys.cpp:149,157`、`AboutWindow.cpp:123`、`DiagnosticsDialog.cpp:154,161` → `QUrl::fromLocalFile(...)`（本地文件/目录，由程序自身路径派生）
  ⇒ **不存在把不可信输入拼接进 URL 或 shell 命令的路径**，也无自定义 URL scheme 处理器。
- `HelpPages.cpp:97` 使用 Win32 `HtmlHelp()` 打开 `.chm`，路径来自配置项 `SDL.HelpFilePath`（用户显式选择或默认 `<base>\..\doc\fceux.chm`）；`subpage` 来自程序内部常量（`::/` + 子页名），非用户输入。
- `web/` 目录为**站点源码**（12 语言 index.html + assets），桌面程序**不加载任何本地网页**（全仓 grep `index.html|QWebEngine|setHtml` 仅命中 `web/` 自身与 `.ts` 翻译串）。
- `QtNetplay.cpp` 全文为 stub（`qNetplay_SendData` 等直接 return 0，注释说明 NetPlay 已被 hotfix4 移除）⇒ **本仓 Qt 侧无网络攻击面**（核心侧 `src/netplay.cpp` 属 B 线）。

### 线程安全（`ConsoleWindow.cpp` / `fceuWrapper.cpp` / `ConsoleEmulatorThread.cpp`）

- 模拟线程与 GUI 线程之间的核心状态通过 `FCEU_WRAPPER_LOCK()`（`fceuWrapper.h:91-98` → `fceuWrapperLock/UnLock`）临界区串行化；GUI 侧修改模拟器状态（如符号表、调试器窗口）均在锁内完成（例：`SymbolicDebug.cpp:819,919` 的 `FCEU_WRAPPER_LOCK()/UNLOCK()` 包住符号表写入）。
- 跨线程的帧计数、音频饿死计数使用 `std::atomic`（`nes_shm->render_count` / `blit_count` / `sndBuf.starveCounter`，见 `diagnostics_report.cpp:154-156`），符合 release/acquire 语义。
- `ConsoleEmulatorThread.cpp` 使用 `nes_shm->runEmulator` 的 atomic relaxed/acquire 与 Qt 信号（`emit finished()/frameFinished()/loadRomRequest()`）跨线程通信。
⇒ 未发现可导致内存破坏的确定性数据竞争。**残余风险（待验证）**：GUI 直接读取模拟器内存的调试器窗口（HexEditor/RamWatch/RamSearch/ppuViewer）是否**全部**在 wrapper 锁内取快照，未逐个函数级验证完毕，建议后续单独立项做「读路径加锁一致性」检查。

---

## 4. 「已核查未发现」清单

1. **命令注入 / 任意进程创建**：`src/` 全树 grep `QProcess|ShellExecute|CreateProcess|system(|popen|WinExec` **零命中**；`os_utils.cpp` 无进程创建调用面。
2. **归档落盘解包 / Zip Slip**：两条后端（minizip、libarchive）**只读不落盘**，条目名不参与任何 `fopen`/写路径拼接 ⇒ 无路径穿越写。
3. **符号链接成员**：libarchive 后端只调用 `archive_read_next_header`，**未启用 `archive_read_disk`**（该 API 才会落地成员）⇒ 不存在符号链接落地攻击。
4. **网络**：Qt 侧 NetPlay 全 stub，无 socket/HTTP 代码。
5. **外部 URL 打开**：全部为常量 https 或程序自身派生的本地路径，无协议混淆、无 `javascript:`/`file:` 注入点。
6. **`web/` 本地网页加载**：桌面程序不加载 `web/` 任何文件。
7. **翻译文件（`lang/*.ts`、`assets/i18n/*.qm`）误导性文本**：抽查 12 语言 `.ts`，除错误提示中的 https 链接外无诱导性 UI 文案；未发现钓鱼式翻译注入。**待验证**：`.qm` 二进制未逐条反编译比对。
8. **主线程注册表**：仅读取 `HKCU\...\Themes\Personalize\AppsUseLightTheme`（`main.cpp:494-497`）判断暗色模式，**无注册表写入**。
9. **崩溃转储/日志权限**：`log_sink.cpp` 使用互斥量保护 `fp`/环形缓冲，轮转逻辑正确（先关句柄再 rename，Windows 兼容）。
10. **AVI 写入路径**：`AviRecord.cpp` / `avi/avi-utils.cpp` / `avi/fileio.cpp` 全为**输出侧**代码（写 AVI），长度字段自产自用，无外部输入驱动 ⇒ 无越界写。
11. **`wave.cpp` / `sound.cpp`**：不解析不可信外部文件（WAV 为导出路径，音频缓冲长度由模拟器内部决定）⇒ 无外部输入溢出点。
12. **`iNesHeaderEditor.cpp`**：读取用 `FCEU_fread(header,1,sizeof(iNES_HEADER),fp) == sizeof(iNES_HEADER)` 严格定长；改写时按固定块 `FCEU_fread(buf,1,sizeof(buf),source)` 拷贝 ⇒ 无长度混淆。
13. **`TasEditor` FM3 工程加载**：顶层 `numberOfPointers` / `dataOffset` 来自文件，但下游 `HISTORY::load`（`history.cpp:1029-1108`）对 `historyTotalItems > historySize` 有显式削减与跳过逻辑，循环上界始终 `≤ historySize`（向量已 `resize(historySize)`）⇒ 未发现越界。
14. **`SymbolicDebug.cpp`**：符号名经 `FCEU_strlcpy`/`safe_strcat` 限长写入；`sizeof(str)` 误用（C-12）只造成截断，无溢出。
15. **minizip / zlib CVE-2018-25032**：本仓**不含 zlib 克隆**，zlib 来自外部（vcpkg）⇒ 该 CVE 不适用于自带代码（外部版本待验证）。
16. **输入后端**（`src/drivers/Qt/input/{sdl,wgi,xinput}_backend.cpp`、`src/input/**` 24 文件）：未发现由输入设备数据驱动的长度计算；`src/input/hypershot.cpp` 仅做 1 字节移位寄存器读写，`bworld.cpp` 无手工指针解引用。

---

## 5. 覆盖文件清单（三态结论）

| 文件 | 结论 | 备注 |
|---|---|---|
| `src/drivers/Qt/fceu_archive.cpp` | **发现** | C-02 C-03 C-05 C-06 |
| `src/utils/unzip.cpp` | **发现** | C-03（成员名 NUL 终止语义） |
| `src/utils/ioapi.cpp` | 已核查未发现 | 纯 fopen/fread 回调封装，无长度/指针算术风险 |
| `src/drivers/Qt/AviRiffViewer.cpp` | **发现** | C-04 C-13 |
| `src/drivers/Qt/avi/gwavi.cpp` / `gwavi.h` | **发现** | C-01（核心）、C-04 的数据缓冲语义 |
| `src/drivers/Qt/avi/fileio.cpp` | 已核查未发现 | 读写原语，长度由调用方控制且一致 |
| `src/drivers/Qt/avi/avi-utils.cpp` | 已核查未发现 | 输出侧 |
| `src/drivers/Qt/AviRecord.cpp` | 已核查未发现 | 输出侧；`getFileBaseName` 调用点计入 C-02 |
| `src/drivers/Qt/AviVideoCodec.cpp` | 已核查未发现 | 编码侧，缓冲区尺寸由 x264/x265 分配并由 `init(w,h)` 固定 |
| `src/drivers/Qt/AviAudioCodec.cpp` | 已核查未发现 | 未见 memcpy/固定栈缓冲模式 |
| `src/drivers/Qt/AviOptionsDialog.cpp` | 已核查未发现 | 纯 UI；`safe_strcat` 限长使用 |
| `src/wave.cpp` / `src/sound.cpp` | 不适用/已核查未发现 | 不解析不可信外部文件 |
| `src/drivers/Qt/ConsoleFile.cpp` | 已核查未发现 | 打开对话框 + `QSettings` 几何持久化 |
| `src/drivers/Qt/ConsoleRecentRom.cpp` | **发现** | C-07 |
| `src/drivers/Qt/ConfigStore.h` | 已核查未发现 | `TypedConfig` 薄封装，QSettings 键名全为字面量 |
| `src/drivers/Qt/config.cpp` | **发现** | C-07 C-10 |
| `src/drivers/common/config.cpp` | 已核查未发现 | `cfg_Parse` 自研解析器，逐行状态机，键值无长度上限但为 std::string |
| `src/drivers/common/configSys.cpp` | **发现** | C-11 |
| `src/drivers/Qt/QtNetplay.cpp` | 不适用 | 全 stub，无网络代码 |
| `src/drivers/Qt/main.cpp` | 已核查未发现 | 仅注册表读（暗色模式）+ 崩溃处理器；`std::strcpy(module,"?")` 为常量写入 |
| `src/drivers/Qt/HelpPages.cpp` | 已核查未发现 | `HtmlHelp` 路径来自配置或默认路径；`subpage` 为内部常量 |
| `src/drivers/Qt/AboutWindow.cpp` | 已核查未发现 | 仅 `openUrl(fromLocalFile("COPYING"))` |
| `src/drivers/Qt/ConsoleUtilities.cpp` | **发现** | C-02 根因 |
| `src/drivers/common/os_utils.cpp` | 已核查未发现 | 无进程创建/注入调用面 |
| `src/drivers/Qt/ConsoleDebugger.cpp` | 已核查未发现 | 调试器为内存读写视图，写入经 wrapper 锁；watchpoint 描述串经 `safe_strcat` 限长 |
| `src/drivers/Qt/HexEditor.cpp` | 已核查未发现 | 内存视图；`getFileBaseName` 调用点计入 C-02 |
| `src/drivers/Qt/RamSearch.cpp` / `RamWatch.cpp` | 已核查未发现 | QSettings 持久化 + 内存扫描，地址范围由核心接口夹取 |
| `src/drivers/Qt/CodeDataLogger.cpp` / `TraceLogger.cpp` | 已核查未发现 | 输出侧（`.cdl`/`.trace` 写入），路径来自用户选择 |
| `src/drivers/Qt/iNesHeaderEditor.cpp` | 已核查未发现 | 严格定长读写 |
| `src/drivers/Qt/ppuViewer*.cpp` | 已核查未发现 | 纯内存视图 + QSettings 几何 |
| `src/drivers/Qt/NameTableViewer.cpp` | 已核查未发现 | 同上 |
| `src/drivers/Qt/StateRecorderConf.cpp` | 已核查未发现 | QSettings 持久化 |
| `src/drivers/Qt/SymbolicDebug.cpp` | **发现** | C-12 |
| `src/drivers/Qt/TasEditor/**` | **发现** | C-14（FM3 偏移）；其余 46 文件未发现越界写 |
| `src/drivers/Qt/log_sink.cpp` | **发现** | C-09 |
| `src/drivers/Qt/diagnostics_report.cpp` | **发现** | C-08 |
| `src/drivers/Qt/MsgLogViewer.cpp` | 已核查未发现 | 只读环形缓冲 + QSettings |
| `src/drivers/Qt/SplashScreen.cpp` | 已核查未发现 | 静态资源 + 翻译加载 |
| `src/drivers/Qt/input/**` | 已核查未发现 | SDL/WGI/XInput 三后端，设备数据不驱动长度计算 |
| `src/input/**`（24 文件） | 已核查未发现 | 含 `bworld.cpp`/`hypershot.cpp`，无手工指针解引用 |
| `src/drivers/Qt/ConsoleWindow.cpp` / `fceuWrapper.cpp` / `ConsoleEmulatorThread.cpp` | 已核查未发现（残余风险见 §3） | 锁 + atomic 模型成立 |
| `resources.qrc` / `assets/i18n/*.qm` / `icons/**` | 已核查未发现（`.qm` 待验证） | 资源清单未见可执行载荷 |
| `src/drivers/Qt/lang/*.ts` | 已核查未发现 | 12 语言，未见诱导性文本 |
| `web/**` | 不适用 | 站点源码，桌面程序不加载 |

---

## 6. 建议修复顺序（仅建议，未实施）

1. **C-01**：删除 `gwavi.cpp` 中 `indent`（死代码）——一行改动即消除栈溢出。
2. **C-02**：把 `getFileBaseName` 改为返回 `std::string`（或加容量参数），并修正全部 20 处调用点。
3. **C-03**：`fceu_archive.cpp` 读名后强制 `filename[sizeof(filename)-1]=0`；中期换 minizip-ng。
4. **C-04**：`AviRiffViewer::processChunk` 读字段前校验 chunk 最小长度。
5. **C-05/C-06**：为归档解压加成员数与总字节上限。
6. **C-07/C-08/C-10**：配置迁至用户配置目录、路径脱敏、目录权限 0700。

---

*本报告仅基于静态分析；所有「可达性」结论均来自代码路径推导，未经动态验证。C-11、C-13、C-14 及 zlib 外部版本标注为「待验证」。*
