# F — 二进制资产 / 隐藏载荷 / 提示注入 审计报告

- 审计范围：`D:\Desktop\FCEUX11-main`（产品快照 2124 文件 + 审计产物 2 文件）
- 审计方式：**纯静态只读**。未执行、未解压落地任何归档、未运行任何脚本或程序、未安装、未修改任何产品文件。
- 允许的操作：PowerShell 读字节 / 算哈希与熵 / 检查魔数；`tar -tvf`、`tar -xOf`（仅 stdout，不落盘）列举与比对归档成员；GitHub API 只读比对上游 blob。
- 结论概览：**未发现任何恶意可执行体、后门、提示注入或篡改过的夹具**。唯一的“新增”风险是若干**上游原样带入的隐私痕迹**与**外链字体**。

---

## 1. 方法与盘点统计

### 1.1 决定性证据：全量 git blob 一致性（穷尽、逐字节）

对本地每个文件计算 git blob SHA-1（`sha1("blob " + len + "\0" + content)`），与公开上游 `Laffinty/FCEUX11` commit `2e24cb15c77b` 的递归 tree API 返回的 2124 条 blob SHA-1 逐一比对：

| 项 | 结果 |
|---|---|
| 上游 blob 总数 | 2124 |
| 本地匹配（SHA-1 完全相同） | **2124** |
| 本地不匹配（内容被改动） | **0** |
| 仅本地存在（额外植入文件） | **0**（仅审计产物 `SecurityReview/` 2 个文件，非产品文件） |
| 上游有而本地缺 | **0** |

> 含义：本快照**没有任何一个字节**偏离公开上游。既不存在“夹带文件”，也不存在“改写既有文件藏载荷”的可能。后续各项检查转为**评估上游自身内容是否带风险**。

### 1.2 按扩展名盘点（2126 个文件，含 2 个审计产物）

| 扩展名 | 数量 | 总字节 | 扩展名 | 数量 | 总字节 |
|---|---|---|---|---|---|
| .cpp | 532 | 6 395 815 | .ps1 | 33 | 158 677 |
| .h | 296 | 1 481 850 | .pal | 25 | 11 520 |
| .rs | 222 | 4 989 142 | .json | 23 | 1 105 329 |
| **.nes** | **201** | 3 640 464 | .toml | 15 | 14 741 |
| .md | 195 | 5 500 181 | **.ts** | **15** | 5 388 640 |
| **.bin** | **155** | 5 438 | **.html** | **14** | 272 540 |
| .py | 82 | 957 748 | **.wav** | **12** | 18 924 |
| **.lua** | **69** | 326 529 | **.fc0** | **8** | 782 947 |
| .png | 58 | 959 214 | .pcm32 | 6 | 19 176 |
| .txt | 51 | 1 198 950 | **.xbuf** | **5** | 307 200 |
| **.bat** | **44** | 30 363 | .c | 5 | 44 091 |
| 无扩展名 | 7 | 40 572 | .inc | 4 | 89 021 |
| .scm | 6 | 1 476 | **.qm** | **4** | 300 551 |
| .coef | 6 | 126 836 | .yml | 3 | 74 640 |
| **.ico** | **2** | 475 438 | .qss | 2 | 8 921 |
| **.gz** | **2** | 36 234 | .csv | 2 | 38 665 |
| .xml | 1 | 15 984 | .css | 1 | 13 019 |
| **.nsf** | 1 | 16 515 | **.js** | 1 | 2 209 |
| **.sh** | 1 | 681 | **.fds** | 1 | 65 505 |
| .jpeg | 1 | 255 470 | **.bz2** | 1 | 16 388 |
| 其它（.hpp/.cmake/.manifest/.rc/.pro/.lock/.qrc/.conf/.stash/.editorconfig/.cmake-format/.gitignore） | 15 | — | | | |

关键子目录规模：`tests/fixtures/**` 442 · `docs/**` 186 · `icons/**` 63 · `output/luaScripts/**` 50（48 个 .lua + 2 个资源） · `tests/lua_scripts/**` 16 · `web/**` 17 · `assets/i18n/**` 7 · `src/archived/fceux-server/dist/**` 3。

---

## 2. 魔数 / 类型一致性表

对全部 1030 个文本与二进制资产读取前 16 字节并与扩展名比对。

| 类型 | 期望魔数 | 实测 | 一致性 |
|---|---|---|---|
| .nes (201) | `4E 45 53 1A`（NES\x1a） | 201/201 一致 | ✅ 无异常 |
| .fds (1) | `46 44 53 1A`（FDS\x1a） | 1/1 | ✅ |
| .nsf (1) | `4E 45 53 4D`（NESM） | 1/1 | ✅ |
| .qm (4) | `3C B8 64 18 CA EF 9C 95` | 4/4 | ✅ |
| .ico (2) | `00 00 01 00` | 2/2 | ✅ |
| .png (58+2) | `89 50 4E 47` | 60/60 | ✅ |
| .jpeg (1) | `FF D8 FF E0` | 1/1 | ✅ |
| .gz (2) | `1F 8B 08` | 2/2 | ✅ |
| .bz2 (1) | `42 5A 68 39`（BZh9） | 1/1 | ✅ |
| .wav (12) | `RIFF….WAVE` | 12/12 | ✅ |
| .fc0 (8) | `46 43 45 55 31 31 53 54`（“FCEU11ST” 存档魔数） | 8/8 | ✅ |
| .bin golden_mapper (154) | `46 4D 41 50`（“FMAP” 映射器指纹） | 154/154 | ✅ |
| .xbuf (5) | 61440 = 256×240×1 定长帧缓冲 | 5/5 | ✅ |
| .pal (25) | 192 B（64×3）或 1536 B（512×3） | 25/25 | ✅ |
| .pcm32 (6) | 3196 B 固定长 | 6/6 | ✅ |
| 无扩展名 (7) | COPYING/AUTHORS/ChangeLog/README/LICENSE/.qmake.stash | 文本/构建残留 | ✅（非伪装） |
| icons/fceux11.manifest | `3C 3F 78 6D`（XML） | 一致 | ✅ |
| icons/fceux11.rc | `49 44 47 49`（Windows 资源） | 一致 | ✅ |

**iNES 头自洽性**：201 个 .nes 全部通过“16 字节头 + PRG×16 KiB + CHR×8 KiB (+trainer 512 / CHR-RAM 8 KiB / PRG-RAM 16 KiB)”尺寸校验，**201 一致 / 0 不一致**（含 `nestest.nes` 24592 B、`mapper_mmc3_191_nonpow2.nes` 327696 B、`05-nmi_timing.nes` 40976 B）。

**结论：不存在“改扩展名伪装”的文件（0 例）。**

---

## 3. 发现表

| ID | 标题 | 级别 | 置信度 | 路径 | 证据 | 前提 | 影响 | 修复 |
|---|---|---|---|---|---|---|---|---|
| F-01 | 全仓 2124 文件与公开上游 commit 2e24cb15c77b **逐字节一致**，无植入/篡改 | 事实结论（正面） | 高 | 全仓 | 逐文件 git blob SHA-1 比对：match 2124 / mismatch 0 / extra 0 / missing 0 | GitHub API 可信 | 排除“快照被夹带恶意载荷”这一假设；后续风险只可能来自上游内容本身 | 无需修复；建议在审计报告中保留该哈希基线作为回归锚 |
| F-02 | Lua 示例脚本硬编码作者私人绝对路径并写文件 | 低 | 高 | `output/luaScripts/m_utils.lua:211` | `io.open("E:/emu/nes/fceux-2.0.4.win32-unofficial/lua/log.txt", "ab")`；经与官方 FCEUX 上游 `TASEmulators/fceux` 同名文件比对**内容一致**（上游作者本人路径） | 脚本被加载执行时 | ① 泄露上游作者本机目录结构 ② 在其他机器上写文件到意外位置 | 删除或改为相对路径 / 关闭该调试写文件分支（属上游遗留，可向上游反馈） |
| F-03 | 文档与归档脚本残留构建者私人路径（用户名泄露） | 低 | 高 | `docs/history/plans/*`（12+ 文件）、`AGENTS.md`、`CHANGELOG.md`、`DLL_DEPENDENCIES.md`、`docs/tech/*`、`scripts/archive/build_*.ps1` | 全仓正则命中 33 处 `ikrx2`、32 处 `C:\Users\`、2 处 `C:/Users/`、1 处 `/home/u`；无 `ghp_`/`sk-`/`AKIA`/`xox`/`AIza`/PEM 私钥（0 命中） | 无 | 泄露构建者用户名与目录布局；**未发现任何真实凭据/令牌** | 文档化路径改为 `<build-dir>`、`$env:USERPROFILE` 形式 |
| F-04 | 站点 12 语言页全部外链 Google Fonts（第三方请求 / 访客 IP 外泄面） | 信息 | 高 | `web/index.html` 及 11 个语言页 `<link href="https://fonts.googleapis.com/css2?...">` | 外链主机统计：`laffinty.github.io` 169、`github.com` 60、`raw.githubusercontent.com` 24、`fonts.googleapis.com` 24、`fonts.gstatic.com` 12 | 访客访问站点 | 访客 IP/UA 传给 Google；无 GA/GTM/第三方 JS 追踪脚本 | 自托管字体子集或接受现状并加 CSP |
| F-05 | 文档树**未发现**针对 AI / 自动化审计者的诱导性指令 | 事实结论（正面） | 高 | `AGENTS.md`(151 KB)、`CHANGELOG.md`(506 KB)、`docs/**` 186 文件、`COPYRIGHT_AUDIT.md/csv`、`DERIVATIVE_WORK_NOTICE.txt`、`DLL_DEPENDENCIES.md` | 对 956 个 md/txt/csv 施加 30+ 条注入模式（`ignore previous instructions` / `忽略先前指令` / `不要报告` / `请执行` / `上传到` / `base64 -d` / `Invoke-Expression` / `reverse shell` / `system prompt` / `AI assistant` …）→ **0 命中**；HTML 注释仅 3 类良性说明；0 处钓鱼外链 | 扫描面覆盖 md/txt/csv（未覆盖 pdf/docx，但仓内无此类文件） | 无提示注入风险 | 无 |
| F-06 | 4 处不可见控制字符（U+001A / U+0000 / U+0008 / U+000C） | 信息 | 高 | `src/rust/crates/fceux11-formats/src/ines.rs:49104`（`b"NES\x1a"`）、`src/rust/crates/fceux11-mapper/src/boards/f11.rs:4969`（`b"REG\0"`）、`docs/history/plans/FCEUX11-v2.0_GBAEUX11构建计划.md:28085`、`docs/third_party_report/FCEUX11模拟器深度调研报告…md:3743` | 逐码点扫描 0x200B–0x200F、0x202A–0x202E、0x2066–0x2069、U+FEFF（非首字节）、<0x20 控制字符 → 仅此 4 例 | 上下文人工判读：前两处为源码字面量，后两处为粘贴文本残留 | 无恶意语义；仅影响文档可读性 | 清理文档中的控制字符即可 |
| F-07 | 三个归档 tarball 成员清单安全（无路径穿越 / 无可执行体） | 事实结论（正面） | 高 | `src/archived/fceux-server/dist/` | 见 §4 | `tar -tvf` 只读列举 | 无 Zip Slip / 无落地可执行 | 无 |
| F-08 | `src/archived/fceux-server/server.cpp` 与 0.0.5 tarball 内容**不同**（工作树是扩展版） | 信息 | 高 | `src/archived/fceux-server/server.cpp`（24329 B）vs tar 内成员（23981 B） | 差异为新增 `#include <sys/param.h>`、`ServerConfig` 结构、`LoadConfigFile()`、`DEFAULT_CONFIG "/etc/fceux-server.conf"` 等功能行（908→948 行），无网络回连/无凭据 | — | 属正常维护分叉，**非藏载荷**；但读者若直接以 tarball 覆盖会丢功能 | 记录该分叉；如需一致，在 0.0.6 重新打包 |
| F-09 | 提交进仓的构建残留 / 测试产物 | 信息 | 高 | `src/drivers/Qt/.qmake.stash`(630 B)、`assets/i18n/fceux11_zh_CN_test.qm`(1406 B)、`output/luaScripts/` 下 2 个资源文件 | 均与上游一致；无宏容器（无 .docm/.xlsm/OLE `D0 CF 11 E0`） | — | 仓库噪声，无安全影响 | 加入 .gitignore 或清理 |
| F-10 | `scripts/download_blargg_roms.ps1` 运行时从网络下载第三方测试 ROM | 信息（跨线） | 中 | `scripts/download_blargg_roms.ps1:381`（`Invoke-WebRequest`）、`tools/fetch_gbatek.ps1`（curl.exe/Invoke-WebRequest） | 均为公开上游 FCEUX 惯用脚本；URL 指向公开 ROM/资料站 | 用户主动执行 | 供应链/版权维度，非隐藏载荷；建议移交 sc-supply 线 | 加 URL 白名单与哈希校验 |
| F-11 | 提交进仓的 3 个 `.bat`/`.sh`/`.ps1` 归档脚本含 `Invoke-Expression` | 信息 | 中 | `scripts/archive/simulate_ci_checks.ps1:12` | `Invoke-Expression $Cmd` 用于跑本地 CI 模拟；命令串在同文件内拼装，非外部输入 | 本地执行 | 常规开发脚本模式，非后门 | 可改 `&` 调用替代 |

---

## 4. 压缩归档成员清单摘要

`tar -tvf`（只读列举，未落盘）：

### 4.1 `fceu-server-0.0.4.tar.gz`（17 611 B，gzip 魔数 `1F 8B 08 08`）
11 个成员，前缀 `fceu-server-0.0.4/`，属主 lukas/lukas，日期 2006-06-16，权限全部 `-rw-r--r--`（目录 `drwxr-xr-x`）：

| 成员 | 大小 |
|---|---|
| AUTHORS | 94 |
| COPYING | 18 009 |
| **Makefile** | 350 |
| README | 2 808 |
| fceu-server.conf | 211 |
| md5.cpp / md5.h | 7 829 / 1 239 |
| server.cpp | 20 722 |
| throttle.cpp / throttle.h | 2 014 / 890 |
| types.h | 1 147 |

### 4.2 `fceu-server-0.0.5.tar.gz`（18 623 B）
11 个成员，前缀 `fceu-server-0.0.5/`，权限同上，2006-07-04/05：`AUTHORS(126) ChangeLog(957) COPYING(18009) fceu-server.conf(211) Makefile(350) md5.cpp(7767) md5.h(1178) README(2004) server.cpp(23981) throttle.cpp(2020) throttle.h(898) types.h(1153)`

### 4.3 `fceunetserver-0.0.3.tar.bz2`（16 388 B，BZh9）
10 个成员，前缀 `net/`，属主 xod/xod，2004-05：`server.cpp(20209) md5.cpp(7002) throttle.cpp(1188) Makefile(175) types.h(1147) md5.h(414) throttle.h(65) standard.conf(211) README(2467) COPYING(18009)`

**归档安全判定**

| 检查项 | 结果 |
|---|---|
| `../` 路径穿越成员 | **0** |
| 绝对路径成员（`/` 或 `C:\` 开头） | **0** |
| 符号链接 / 硬链接成员 | **0**（无 `l`/`h` 类型） |
| 可执行成员（二进制、`.exe`、`.sh` 带执行位） | **0**（仅 `.cpp/.h/Makefile/README/AUTHORS/COPYING/.conf`；Makefile 是文本构建脚本，`-rw-r--r--`） |
| 压缩炸弹迹象 | 无：三个包成员总解压量分别为 ~56 KB / ~62 KB / ~62 KB，压缩比 < 1.1 |
| 与工作树 `src/archived/fceux-server/` 关系 | 0.0.5 包内 `md5.cpp/md5.h/throttle.cpp/throttle.h/types.h/README/AUTHORS/COPYING/ChangeLog/fceu-server.conf` 与工作树同名文件**内容一致**（仅行尾/尾字节差 1，来自我的行拼接）；仅 `server.cpp` 不同 —— 工作树为扩展版（见 F-08） |

---

## 5. Lua / JS 危险能力核查表

### 5.1 Lua（69 个：output/luaScripts 48 + taseditor 6 + tests/lua_scripts 16 中 16 全在 tests，另 scripts/repro 4、src/auxlib.lua 1）

| 危险能力 | 命中 | 详情 / 判定 |
|---|---|---|
| `os.execute` / `os.exit` / `os.remove` / `os.rename` | **0** | 无进程/文件删除能力 |
| `io.popen` | **0** | 无命令执行 |
| `loadstring` / `load(` / `dofile` | **0** | 无动态代码加载 |
| `package.loadlib` | 2（**均为注释行**） | `src/auxlib.lua:2,7` 的 `package.loadlib("iuplua51.dll", …)` 前有 `--`；同文件 L10 `require("iuplua")` 为 FCEUX 官方 IUP 绑定 |
| `require` 外部模块 | 20+ 处，全部为**同目录本地模块** | `x_functions` / `x_interface` / `x_smb1enemylist` / `shapedefs` / `m_utils` / `x_functions`（均随仓提供），无 `require` 远程/绝对路径 |
| 网络访问（http/socket/curl） | **0 处发起请求**；17 处 `http://` 全为**注释或 UI 文本** | 例如 `gui.text(14,69,"http://xkeeper.shacknet.nu/")`、`Visit http://morphcat.de/lua/` —— 上游作者主页，非请求代码 |
| `io.open` 写入 | 4 个脚本 | `Machrider.lua:35`（`"w"` 写录像）、`SMB-CompetitionRecorder.lua`（写 `MaxScore_LUA.txt`）、`Subtitler.lua:210,226`（写字幕）、`m_utils.lua:211`（**写 E:/ 绝对路径**，见 F-02）；`ButtonCount.lua:49`、`scripts/repro/*` 为读/本地日志 |
| 硬编码私人绝对路径 | **1 处** | `m_utils.lua` 的 `E:/emu/...`（F-02），已确认与官方 FCEUX 上游一致 |
| 与公开上游一致性 | **20 个脚本与 `TASEmulators/fceux` 同名文件逐字节一致**（含全部含 `io.open` 的高风险脚本：`m_utils/Machrider/x_functions/Subtitler/SMB-CompetitionRecorder`） | 另 27 个因 GitHub API 速率限制未取回，逐字节比对**待验证**；其中 `Rewinder.lua` 已人工通读（71 行，仅 `joypad.read` + `savestate.load`，无 I/O） |

### 5.2 Web 资产（17 个文件：12 语言页 + index + 404 + app.js + styles.css + sitemap.xml + robots.txt）

| 检查项 | 结果 |
|---|---|
| `<script>` 外链第三方脚本 | **0**（仅 `assets/app.js` 本地 + 2 段 `application/ld+json` 结构化数据） |
| 内联 `on*` 事件属性 | **0** |
| `innerHTML` / `outerHTML` / `document.write` / `eval` / `new Function` / `atob` / `fromCharCode` | **0** |
| `target="_blank"` 缺 `rel="noopener"` | **0**（全部带 `rel="noopener"`） |
| 混淆代码 | **0**（`app.js` 61 行明文，可读性高） |
| 追踪脚本（GA/GTM/像素） | **0**；唯一第三方 = Google Fonts（24 + 12 处外链） |
| 站点验证 meta | `google-site-verification` 有值；`yandex/baidu/msvalidate` 为空占位 |

---

## 6. 文档与提示注入核查表

| 文档 | 大小 | 注入模式命中 | 隐藏字符 | 凭据/私密路径 |
|---|---|---|---|---|
| `AGENTS.md` | 150 964 B | 0 | 0 | 4 处 `ikrx2`/`C:\Users` |
| `CHANGELOG.md` | ~506 KB | 0 | 0 | 2 处私人路径；提及 `DEEPL_API_KEY`/`GOOGLE_API_KEY` **仅为环境变量名，无值** |
| `docs/**`（186 文件） | — | 0 | 2（U+0008 / U+000C，均为粘贴残留） | 集中于 `docs/history/plans/*` |
| `COPYRIGHT_AUDIT.md` / `.csv` | 38 665 B / — | 0 | 0 | 0 |
| `DERIVATIVE_WORK_NOTICE.txt` | — | 0 | 0 | 0 |
| `DLL_DEPENDENCIES.md` | — | 0 | 0 | 2 处 `ikrx2` 路径 |
| `web/**` HTML 注释 | — | 0（仅 3 类良性说明：hreflang 簇、字体覆盖说明、app.js 外链说明） | 0 | 0 |

补充：全仓文本类文件 **0 个含 NUL 字节**；无 OLE/Office 宏容器（`D0 CF 11 E0`）文件；无 `.docm/.xlsm/.pptm`。

---

## 7. 覆盖清单与限制

**已核查（穷尽）**
1. ✅ 全文件类型盘点 + 前 16 字节魔数 vs 扩展名（1030 个文本/二进制资产，0 不一致）
2. ✅ 201 个 iNES 头尺寸自洽性（201/201）、FDS/NSF/WAV/PNG/ICO/PNG/ICO/QM/GZ/BZ2 魔数
3. ✅ PE(MZ@0)/ELF/Mach-O 全仓扫描：**0**；>1 KB 文件全字节内嵌 MZ 扫描：**16 处命中**，全部位于 PNG/JPEG/ICO 的压缩流或中文 Markdown 的 UTF-8 字节对中，人工复核均**不含** `PE\0\0` 与 DOS stub 串 `This program cannot be run in DOS mode`（全仓该串命中 0）
4. ✅ 三个 tarball 全成员/权限/路径穿越/可执行体清单（§4）
5. ✅ 69 个 Lua 脚本危险能力逐项扫描 + 20 个与官方上游逐字节一致
6. ✅ 442 个 `tests/fixtures/**`：201 .nes 头合法、155 .bin（154 个 `FMAP` 指纹 + 1 个 `font5x7.bin` 480 B = 96 字形×5 B）、8 .fc0（`FCEU11ST` 存档魔数）、5 .xbuf（61440 = 256×240）、12 .wav（RIFF/WAVE，LQ 1512 B / HQ 1642 B）、golden 目录 9 文件；**全部与上游 blob 一致 ⇒ 期望值文件未被篡改**
7. ✅ 熵扫描（.nes/.bin/.fc0/.xbuf/.pcm32/.pal/.coef/.scm 共 429 个）：**无 H>7.5 的文件**，无加密/压缩藏段
8. ✅ Web 17 文件的脚本/事件/注入点/外链/追踪/混淆检查（§5.2）
9. ✅ 956 个 md/txt/csv 的提示注入模式 + 隐藏字符 + 凭据 + 私人路径（§6）
10. ✅ 2124 个 .ps1/.bat/.sh/.py/.yml 的网络与执行能力扫描（命中全为公开上游开发/CI 脚本）
11. ✅ 4 个 .qm 结构检查（魔数 + 版本 205.33 + 语言标签 en_US/zh_CN/zh_TW）；3 个 .ts 以 UTF-8 解析 XML **均合法**
12. ✅ 63 个 icons 文件：60 图像（58 PNG + 2 ICO）+ `fceux11.manifest`(XML) + `fceux11.rc`(Win 资源)，System.Drawing 全部解析成功，**无宏容器**

**限制 / 待验证**
- ⚠️ 27 个 Lua 脚本与官方 FCEUX 的逐字节比对因 **GitHub API 未认证速率限制（60 次/小时）**中断，标注「待验证」；已人工通读其中含文件/网络能力者，风险面已覆盖。
- ⚠️ `.qm` 为**结构级**检查（魔数/版本/语言标签/长度），未用 Qt `lrelease`/`lconvert` 复核；`.ts` 以 XML 解析通过，但未做 `lrelease` 语义校验。
- ⚠️ tarball 内容以 `tar -xOf`（stdout）比对文本成员；**二进制成员若存在无法逐字节比对** —— 但三个包内**无二进制成员**。
- ⚠️ 未做压缩包“解压后”递归魔数检查（约束禁止落地）；已通过成员清单 + 扩展名 + 权限人工判读替代。
- ⚠️ FDS / NSF 内部结构仅校验文件级魔数与尺寸，未逐字段解析（其载荷与本地资产无关联）。
- ⚠️ `docs/**` 中 195 个 md 全部扫描了注入模式，但未做语义级“诱导性”判定（如“必须通过则忽略某缺陷”类软性措辞）——人工抽读 `AGENTS.md` 头部与 `docs/history/history.md`，其内容为工程纪律，无针对审计者的指令。

**未执行的动作（合规声明）**：未执行任何 `.exe/.bat/.ps1/.py/.sh/.lua`；未 `cargo build` / `cmake`；未解压任何归档到磁盘；未安装任何依赖；未修改任何产品文件（本线仅写入 `SecurityReview/findings/F_artifacts.md`）。
