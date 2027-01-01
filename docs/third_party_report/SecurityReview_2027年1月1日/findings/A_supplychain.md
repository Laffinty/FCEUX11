# A 线审计报告：构建 / CI / 脚本 / 供应链

- 审计对象：`D:\Desktop\FCEUX11-main`（FCEUX11 v2.1.5，Windows NES/FDS/NSF/UNIF/GBA 模拟器，Qt6 + Rust 混合构建）
- 审计线：构建 / CI-CD / 脚本与工具链 / 依赖供应链 / 发布制品 / 归档网络服务
- 审计方式：**纯静态**。未编译、未运行仓库内任何 exe/bat/ps1/py/sh/测试、未安装依赖、未修改任何产品文件或配置。
  允许的操作：`read` / `grep` / `glob` 与只读 PowerShell（列目录、读字节、算哈希、正则检索、`tar -tzf/-tjf` 只列归档成员不落盘）。
- 前置事实（由上游任务给出，本报告采信）：本快照 2124 个文件与公开上游 `Laffinty/FCEUX11` commit `2e24cb15c77b` 的 blob 逐一 SHA-1 一致（差异 0）。
  ⇒ **不存在「相对上游的篡改」**；本报告的结论全部针对**上游代码自身**的构建/CI/供应链风险面。
- 边界声明：`tools/fetch_gbatek.ps1`、`scripts/setup_vcpkg.ps1` 等脚本属**手工维护者工具**，未进入任何 CI 步骤；
  `src/archived/fceux-server/**` 属**归档代码**，未进入任何构建目标（见 A-19 / §4）。

---

## 1. 范围与方法

### 1.1 覆盖的审计面（与任务清单逐项对应）

| # | 审计面 | 结论概览 |
|---|---|---|
| 1 | `CMakeLists.txt` / `cmake/` / `src/CMakeLists.txt` / `src/rust/CMakeLists.txt` / `tests/CMakeLists.txt` | 无 `FetchContent` / `ExternalProject` / `file(DOWNLOAD|COPY|ARCHIVE_EXTRACT)` / `install()`；**无网络构建步骤**（Rust 侧仅一个待验证项 A-17）；**安装规则不存在 ⇒ 构建不可能写系统目录**（A-18） |
| 2 | `.github/workflows/{f11qa,release,pages}.yml` | 24 处 `uses:` **无一 pin 到 commit SHA**（A-01）；2 处命令注入面（A-02 / A-03）；`permissions:` 未最小化（A-04 / A-11）；制品无签名/校验和/attestation（A-07） |
| 3 | `scripts/**`（148 文件）+ `tools/**`（16） | 2 处无校验下载（A-05 / A-06）；1 处「下载并执行远端代码」（A-08）；**凭据处理合规**（A-20）；命令拼接无注入 |
| 4 | `vcpkg.json` / `Cargo.toml` / `Cargo.lock` / `src/rust/build.rs` | 无 git 依赖、无 path 外依赖，来源全部 `registry+https://github.com/rust-lang/crates.io-index`；`builtin-baseline` 已钉（A-18）；build.rs 执行 PATH 上的任意 `cbindgen.exe`（A-10） |
| 5 | `src/archived/fceux-server/**`（含 3 个归档） | 归档成员已逐个核对，**无隐藏文件**；工作树 `server.cpp` 与 0.0.5 tarball 的差异**仅可移植性补丁**，无后门（A-19）；但代码本身存在内存安全与认证缺陷（A-12） |
| 6 | 发布与制品 | `copy_dependencies.ps1` **无 DLL 白名单**，与 `DLL_DEPENDENCIES.md` 无交叉核对（A-09）；`COPYRIGHT_AUDIT.*` 抽样核对**与实际一致**（A-22） |

### 1.2 实际读取 / 检查的文件清单

**完整读取（read）**：
`CMakeLists.txt`、`.github/workflows/release.yml`、`.github/workflows/pages.yml`、`.github/workflows/f11qa.yml`（1017 行全文）、
`vcpkg.json`、`src/rust/Cargo.toml`、`src/rust/build.rs`、`src/rust/CMakeLists.txt`、
`src/CMakeLists.txt`（L750–852 及其 grep 全量面）、
`scripts/download_blargg_roms.ps1`、`scripts/fetch_roms_from_mirror.py`、`scripts/i18n_translate.py`（L1–220）、
`scripts/copy_dependencies.ps1`、`scripts/check_release_gates.py`、`scripts/do_build.ps1`、`scripts/setup_vcpkg.ps1`、
`scripts/train_pgo.ps1`、`scripts/genGitHdr.bat`、`scripts/archive/simulate_ci_checks.ps1`、
`scripts/license_headers/third_party_whitelist.json`、
`src/archived/fceux-server/server.cpp`（全文 947 行）、`src/archived/fceux-server/dist/*`（成员清单）、
`DLL_DEPENDENCIES.md`、`COPYRIGHT_AUDIT.md`（L1084–1163）、`COPYRIGHT_AUDIT.csv`（表头 + 分桶统计）、
`tests/fixtures/f11qa_mirror_pin.json`、`tools/fetch_gbatek.ps1`（L1–120）、
`src/rust/crates/fceux11-lua/Cargo.toml`、以及全部 11 个 `src/rust/**/Cargo.toml`（依赖边扫描）。

**grep / glob / 只读 PowerShell 扫描**：
全部 `CMakeLists.txt`（`install(` / `execute_process` / `FetchContent` / `ExternalProject` / `file(DOWNLOAD|COPY|ARCHIVE)` / `add_custom_command|target` / `add_subdirectory` / `GLOB`）、
`scripts/**`（`*.ps1` / `*.py` / `*.bat` 网络下载、哈希校验、`Invoke-Expression` / `Start-Process` / `cmd /c` / `os.system` / `shell=True`）、
`tools/**`（同上）、全仓（硬编码 API key / 私钥模式）、`Cargo.lock`（全量 crate 名与 `source =` 行）、
`.gitmodules`（不存在）、`.github/**`（`permissions:` / `uses:` / `attest|checksum|sha256|provenance|cosign|gpg`）、
归档成员 `tar -tzf/-tjf` 与逐成员 SHA-1（`git hash-object`）。

---

## 2. 发现表

| ID | 标题 | 严重级别 | 置信度 | 位置 file:line | 可利用前提 | 影响 | 修复建议 |
|---|---|---|---|---|---|---|---|
| A-01 | 全部 24 处第三方 GitHub Action 未 pin 到 commit SHA | **High** | 高 | `.github/workflows/f11qa.yml:117,126,131,136,142,182,206,308,335,711`；`release.yml:70,132,164,170,182,193,198,203,294,306,310`；`pages.yml:29,31,35,47` | 攻击者取得某个 action 仓库的 tag 写权限（或上游 tag 被劫持） | CI 内任意代码执行；可窃取 `GITHUB_TOKEN`、篡改发布制品 | 全部改 pin 到 40 位 commit SHA（`uses: owner/repo@<sha> # vX.Y.Z`）；`lukka/get-cmake@latest` / `dtolnay/rust-toolchain@stable` 两个浮动引用优先 |
| A-02 | `release.yml` 的 `workflow_dispatch` 输入被直接插入 bash（命令注入） | **High** | 高 | `.github/workflows/release.yml:79`（`inputs.version`）、`:150`（`inputs.wait_timeout_minutes`） | 需要仓库 Actions **写权限**（维护者级） | 在带 `contents: write` 的 job 中执行任意命令 ⇒ 可直接改 tag / 伪造 Release | 把输入改为经 `env:` 传入并用 `shell: bash` + 引号化变量；先校验再赋值（校验须**先于**赋值，见 L86 现状） |
| A-03 | `f11qa.yml` 把 `github.base_ref` 插入 pwsh 命令 | **Medium** | 高 | `.github/workflows/f11qa.yml:455`、`:505` | 需要仓库写权限（创建一个含 `$()`/`;` 的分支并提 PR；git 允许分支名含 `$` `(` `)` `;`） | CI 内任意命令执行 | 改用 `env: BASE_REF: ${{ github.base_ref }}` + `$env:BASE_REF`，或用 `github.event.pull_request.base.sha` |
| A-04 | `f11qa.yml` 完全没有 `permissions:` 块 | **Medium** | 高 | `.github/workflows/f11qa.yml:65–91`（触发器与 job 定义之间无 permissions） | 仓库默认 token 权限为宽松（read-write）时 | `GITHUB_TOKEN` 权限超出最小化需要；L745 的 `gh pr comment` 需要写权限 | 顶层加 `permissions: {contents: read}`，仅在「Baseline Drift Detection」step 上按需提权 |
| A-05 | blargg ROM 从**可变** `master` 分支下载且**无哈希校验** | **Medium** | 高 | `scripts/download_blargg_roms.ps1:24`（URL）、`:381`（下载）、`:367–377`（仅大小检查）、`:405–408`（失败只告警） | CI 触发；或上游镜像仓被投毒 | 未校验的第三方字节进入 CI 并被模拟器 `LoadGame` 解析（解析器攻击面）；下载失败**不**使 CI 变红 | 镜像内容改为按 SHA 固定；引入 `blargg_manifest.json` 里的 SHA-256 逐文件校验；失败 `exit 1` |
| A-06 | ROM 镜像的信任根是镜像自身（tag 优先于钉死的 commit SHA），且 blargg 树整棵复制**不逐文件校验** | **Medium** | 高 | `scripts/fetch_roms_from_mirror.py:110–113`（tag 分支优先）、`:148–180`（SHA256SUMS 自校验）、`:374–391`（blargg 树无哈希校验直接复制） | CI 触发 + 镜像仓或其 tag 被投毒 | `SHA256SUMS.txt` 与 ROM 同源 ⇒ 校验只能证明「与快照自洽」，不能证明「来源可信」；未被列进 SHA256SUMS 的文件可静默进入 fixtures | 强制以 `mirror_commit_sha` 检出（tag 只作存在性探测）；把期望哈希固化进本仓 fixture；blargg 树逐文件比对 |
| A-07 | 发布制品无 SHA-256 / 签名 / attestation；跨 job 传递未做 digest 核对 | **Medium** | 高 | `.github/workflows/release.yml:293–299`（upload-artifact）、`:310–313`（download-artifact）、`:376–378`（curl 上传） | 维护者触发发布 | 下游无法验证下载到的 zip 与构建产物一致；无 provenance 证据 | 生成 `SHA256SUMS.txt` 随附件发布；用 `actions/attest-build-provenance` + `gh attestation verify`；`download-artifact` 侧核对 digest |
| A-08 | `setup_vcpkg.ps1` 从网络克隆**未固定**的 vcpkg 并**直接执行**其 `.bat` | **Medium** | 高 | `scripts/setup_vcpkg.ps1:30`（`git pull`）、`:33`（`git clone` 默认分支）、`:38`（`bootstrap-vcpkg.bat`）、`:48`（按名字装包） | 维护者手工执行（非 CI） | 下载并执行未经完整性校验的远端脚本/二进制 | 固定到具体 commit SHA；校验脚本签名/哈希后再执行；用 `vcpkg.json` 的 `builtin-baseline` 锁端口版本 |
| A-09 | 打包 DLL 无白名单，与 `DLL_DEPENDENCIES.md` 无交叉核对 | **Medium** | 中 | `scripts/copy_dependencies.ps1:196–207`（按 PE 依赖闭包从 vcpkg bin 复制）、`:268–271`（仅查「未解析」） | 需污染 vcpkg 安装树（供应链）或本地环境 | 超出文档清单的 DLL 会被静默打进发布包（例如额外带一个 openssl / 插件 DLL） | 维护一份**期望 DLL 清单**并在打包时比对，多出即失败；每次打包记录清单哈希 |
| A-10 | `build.rs` 执行 PATH/工具链目录上的 `cbindgen.exe`，而非钉住的 build-dependency | **Medium** | 中 | `src/rust/build.rs:172–193`（`find_cbindgen`）、`:13/29/45/61/77/93/109/125`（8 次 `Command::new`） | 攻击者能污染 PATH 或 `.cargo/bin` | 构建期执行任意二进制；且生成头（`fceux11_rust.h`）可被替换 → 影响 C++ 侧 ABI | 改为使用 build-dependency 提供的 cbindgen（`env!("CARGO")` 旁路径并**校验版本 == 0.29.3**），或改为纯 build.rs 生成、不再调外部可执行文件 |
| A-11 | `release.yml` 的 `contents: write` 施加到**全部** job | **Medium** | 高 | `.github/workflows/release.yml:52–54`（顶层 `permissions`） | 任意 job 被攻陷 | `preflight` / `gate-ci` 两个只需读的 job 也持有写权限 | 把 `contents: write` 下沉到 `release` job；`preflight`/`gate-ci` 设 `contents: read` |
| A-12 | 归档 `fceux-server` 存在内存安全缺陷 + 弱认证（但**不参与构建**） | **High**（若启用）／**Info**（现状） | 高 | `src/archived/fceux-server/server.cpp:463–468`（`NickUnique` 越界）、`:229`（`*(bp-1)` 前越界）、`:363–368`（MD5 口令比对）、`:840`（`INADDR_ANY`） | 仅当有人把该服务端编译并部署上线 | 远程可触发越界读 / 空指针解引用；口令为 MD5 且明文传输、可重放 | 见 §3.12；建议**删除**该归档（已无上游对应）或至少加 README 警示「不可部署」 |
| A-13 | CI 缓存 restore-keys 过宽 + 缓存了 `~/.cargo/git` | **Low** | 中 | `.github/workflows/f11qa.yml:189–190`、`:213–215`、`:311–312`、`:338–339`；`release.yml:177–179`、`:185–186` | 缓存作用域/分支模型被误配；或跨分支缓存可读 | 理论上可复用他人分支写入的缓存条目（vcpkg 二进制缓存 / cargo registry / ROM 树） | 收紧 restore-keys 前缀；`~/.cargo/git` 无 git 依赖时直接去掉；把 vcpkg 二进制缓存按 ABI hash 隔离 |
| A-14 | 文档承诺 `cmake --install`，但**仓库内无任何 install() 规则** | **Low** | 高 | `DLL_DEPENDENCIES.md:18`（`cmake --install build --prefix dist`）；全仓 CMakeLists `install(` = 0 命中 | 无（文档缺陷） | 运维按文档操作会得到空目录；也让人误以为存在系统级安装路径 | 删除该行或补 `install()` 规则；实际发布路径就是 `copy_dependencies.ps1` |
| A-15 | `COPYRIGHT_AUDIT.md` 指向已删除的 `ci.yml` | **Low** | 高 | `COPYRIGHT_AUDIT.md:1102–1103`（"wired into `ci.yml`"） | 无（文档缺陷） | 审计链路的「门禁在哪」指错文件 | 改为 `f11qa.yml`（门禁实际在 `.github/workflows/f11qa.yml:156–157`） |
| A-16 | `genGitHdr.bat` 参数未加引号，且把 git remote URL 原样写入 C++ 源码 | **Low** | 中 | `scripts/genGitHdr.bat:2`（`set OUTPUT_DIR=%1`）、`:6–7`、`:17`（`echo #define FCEUX_GIT_URL "%GIT_URL%"`） | 需要控制本仓 git remote 配置（维护者级）；构建目录含空格即失效 | URL 含 `&`/`"` 时 cmd 会解释元字符 ⇒ 生成文件被污染 / 构建期命令注入 | 用 `set "OUTPUT_DIR=%~1"`；对 URL 做白名单字符过滤后再写入 |
| A-17 | Rust 依赖 `mlua` 的 `vendored` 特性 ⇒ 构建期从网络下载 Lua 源码 | **Medium**（待验证） | 低 | `src/rust/crates/fceux11-lua/Cargo.toml:21`（`features = ["lua51","vendored"]`）；`src/rust/Cargo.lock` 内 `lua-src 547.0.0`、`luajit-src 210.5.12+a4f56a4`（checksum 已钉） | 具备网络访问的构建环境 | 构建期下载第三方源码 ⇒ 引入网络构建步骤；若上游 crate 的下载未做哈希校验则风险显著 | **待验证**：确认 `lua-src 547.0.0` / `luajit-src 210.5.12` 的 `build.rs` 是否对下载的 tarball 做 SHA-256 校验（方法：查 crates.io 上该版本源码的 `build.rs`；本地可解包 `~/.cargo/registry/src/**/lua-src-547.0.0/build.rs`）。若未校验 ⇒ 改用 `vendored` + 预置源码或改用系统 Lua |
| A-18 | 构建系统**不写系统目录**、无外部下载/执行 | **Info**（已核查通过） | 高 | `CMakeLists.txt:308,312`（仅 `add_subdirectory(src/tests)`）、`:323–341`（唯一 `add_custom_target` = cppcheck lint）、`src/CMakeLists.txt:816–819`（`genGitHdr.bat`）、`src/rust/CMakeLists.txt:59–70`（`cargo build`）、`vcpkg.json:79`（`builtin-baseline` 已钉） | — | — | 无需修复；保持现状并在评审清单中标注 |
| A-19 | `fceux-server` 归档成员核对：与工作树**无隐藏文件**，差异仅为可移植性补丁 | **Info**（已核查通过） | 高 | `src/archived/fceux-server/dist/*`（`tar -tzf/-tjf` 成员清单）；`server.cpp` 与 0.0.5 tarball 逐成员 SHA-1 比对 | — | — | 无需修复 |
| A-20 | **未发现硬编码凭据**（DEEPL / GOOGLE API key 均取自环境变量） | **Info**（已核查通过） | 高 | `scripts/i18n_translate.py:201`（`DEEPL_API_KEY`）、`:206`（`GOOGLE_API_KEY`）、`:154`（`Authorization` 头）；全仓正则扫描 `AIza…` / `:fx` / `ghp_` / `BEGIN (RSA|OPENSSH|PRIVATE)` 仅命中上述**占位符与文档** | — | — | 无需修复 |
| A-21 | `copy_dependencies.ps1` 的 `$unresolved` 收集后从未使用 | **Info** | 高 | `scripts/copy_dependencies.ps1:175`、`:205`（写入）、之后无读取 | — | 死变量；实际把关由 L268–271 的自检承担 | 删除或改为「未解析即致命」 |
| A-22 | `COPYRIGHT_AUDIT` C 桶第三方文件**确带自有许可文本**（抽样核对一致） | **Info**（已核查通过） | 高 | `COPYRIGHT_AUDIT.md:1112–1129`；抽样：`src/utils/ioapi.cpp`、`src/utils/unzip.cpp`（minizip/zlib）、`src/drivers/common/hq2x.cpp`/`hq3x.cpp`（LGPL-2.1）、`src/drivers/common/nes_ntsc.c`/`nes_ntsc_impl.h`（LGPL-2.1）、`src/emufile.h`（MIT）、`src/boards/emu2413.c`（**确无**许可文本，与 §6.5 声明一致） | — | — | 无需修复 |

---

## 3. 发现详述

### 3.1 A-01 —— 第三方 Action 未固定到 commit SHA（High）

**证据（全部 24 处 `uses:`，无一处使用 40 位 SHA）**

`.github/workflows/f11qa.yml`
```
117:      - uses: actions/checkout@v4
126:      - uses: ilammy/msvc-dev-cmd@v1
131:      - uses: lukka/get-cmake@latest          ← 浮动 tag
136:      - uses: dtolnay/rust-toolchain@stable   ← 浮动 tag
142:      - uses: actions/setup-python@v5
182/206/308/335:  uses: actions/cache@v4
711:      - uses: actions/upload-artifact@v4
```
`.github/workflows/release.yml`：`70,132,164` `actions/checkout@v4`；`170,182` `actions/cache@v4`；
`193` `ilammy/msvc-dev-cmd@v1`；`198` `lukka/get-cmake@latest`；`203` `dtolnay/rust-toolchain@stable`；
`294` `actions/upload-artifact@v4`；`306` `actions/checkout@v4`；`310` `actions/download-artifact@v4`。
`.github/workflows/pages.yml`：`29` `actions/checkout@v4`；`31` `actions/configure-pages@v5`；`35` `actions/upload-pages-artifact@v3`；`47` `actions/deploy-pages@v4`。

**数据流与可达性**
`uses:` 引用由 GitHub 在 job 启动前从 action 仓库的**可变引用**（tag / branch）解析并下载执行。
`@latest` / `@stable` 是会随上游仓库移动的浮动引用；`@v1`/`@v4` 虽为版本 tag，但 tag 本身可被上游重打（force-push）。
**无需修改本仓代码**即可达成 ⇒ 攻击者只需对任一 action 仓库取得 tag 写权限。
风险面最大的三个：`lukka/get-cmake`（下载并解压 CMake 二进制到 runner PATH）、`dtolnay/rust-toolchain`（下载 rustup 工具链）、
`ilammy/msvc-dev-cmd`（改写 runner 环境）。

**可利用前提分类**：**需 CI 触发**（无需维护者在本仓做任何事）。一旦 `f11qa`/`release` 被触发即在 runner 上执行被劫持的 action 代码，
该 action 可读取 `GITHUB_TOKEN`（`release.yml` 的 job 持 `contents: write`）、读取/篡改工作区、伪造制品。

**修复建议**
```yaml
- uses: lukka/get-cmake@5240862ce9ba4d28b226d9376bd4ca29b4724f2 # v3.29.2
```
（逐一换成上游发布的 commit SHA，注释写版本号；`@latest` / `@stable` 两个浮动引用必须换掉。）

### 3.2 A-02 —— `release.yml` 的 `workflow_dispatch` 输入命令注入（High）

**证据**
`.github/workflows/release.yml:74–92`
```yaml
      - name: Resolve version
        id: v
        run: |
          set -euo pipefail
          if [ -n "${{ inputs.version }}" ]; then
            V="${{ inputs.version }}"                      # ← L79
          else
            MAJOR=$(grep -oE 'FCEU_VERSION_MAJOR[...]*' src/version.h | ...)
            ...
          fi
          if ! echo "$V" | grep -qE '^[0-9]+\.[0-9]+\.[0-9]+$'; then
            echo "::error::version '$V' is not X.Y.Z"; exit 1   # ← L86–88 校验在赋值之后
          fi
```
`.github/workflows/release.yml:146–150`
```yaml
      - name: Wait for F11QA / Pages
        env:
          GITHUB_TOKEN: ${{ secrets.GITHUB_TOKEN }}
        run: |
          python3 scripts/check_release_gates.py             --repo "${{ github.repository }}"             --sha "${{ github.sha }}"             --timeout-min "${{ inputs.wait_timeout_minutes }}"
```

**数据流与可达性**
GitHub Actions 在执行前把 `${{ }}` 做**文本替换**，替换结果直接进入脚本正文。
- L79：`V="$(id)"` —— bash 在双引号内仍会做命令替换 ⇒ 注入成立。
  由于**校验（L86）在赋值（L79）之后**，格式校验拦不住命令替换。
- L150：`inputs.wait_timeout_minutes` 同样直接进入命令行，且**完全没有校验**。
- 该 job 位于 `preflight` job，**持有 `contents: write` 的 `GITHUB_TOKEN`**（workflow 级 `permissions`，见 A-11）⇒ 注入的命令可创建/移动 tag、伪造 Release。

**可利用前提分类**：**需维护者权限**（能触发 `workflow_dispatch` 并填写 input 的人）⇒ 不构成「任意公网用户可利用」，但属于
**特权提升路径**：一个只被授予「手动跑发版」的角色，实际获得了在发版流水线里执行任意命令的能力。

**修复建议**
```yaml
        env:
          VERSION_INPUT: ${{ inputs.version }}
        run: |
          set -euo pipefail
          V="${VERSION_INPUT:-}"
          if ! printf '%s' "$V" | grep -qE '^[0-9]+\.[0-9]+\.[0-9]+$'; then
            echo "::error::bad version"; exit 1
          fi
```
即：**先校验、后使用**；`wait_timeout_minutes` 同理改为 env 传入并 `[[ "$X" =~ ^[0-9]+$ ]]` 校验。

### 3.3 A-03 —— `github.base_ref` 插入 pwsh（Medium）

**证据**
`.github/workflows/f11qa.yml:455`
```powershell
$changed = git diff --name-only origin/${{ github.base_ref }}...HEAD | Where-Object {
```
`.github/workflows/f11qa.yml:505`
```powershell
$changed = git diff --name-only origin/${{ github.base_ref }}...HEAD | Where-Object {
```
（两处分别在 "Golden savestate drift check" 与 "Bus dispatch site drift check"。）

**数据流与可达性**
`github.base_ref` 是 PR 的**基分支名**。`git check-ref-format` 允许分支名包含 `$`、`(`、`)`、`;`、`&`。
替换后文本为 `origin/x$(id)...HEAD`，pwsh 在**未加引号**的上下文中会执行 `$(id)`。
`actions/checkout` 使用 `fetch-depth: 0`（`f11qa.yml:120`）⇒ 所有分支引用都被取到本地，攻击者创建的分支会作为 `origin/<name>` 存在。

**可利用前提分类**：**需维护者权限**（能创建分支 + 提 PR）。
**判定**：真实可达，但影响面局限于 CI runner（无 `contents: write`，见 A-04）。

**修复建议**：`git diff --name-only "origin/$env:BASE_REF...HEAD"`，`BASE_REF` 由 `env:` 注入；更稳妥的写法是直接用
`${{ github.event.pull_request.base.sha }}`（一个不可注入的 SHA）。

### 3.4 A-04 / A-11 —— `permissions:` 未最小化（Medium）

**证据**
- `f11qa.yml`：**全文无 `permissions:` 关键字**（`grep 'permissions:' .github/workflows/*.yml` 仅命中 `pages.yml:16` 与 `release.yml:52`）。
  ⇒ `GITHUB_TOKEN` 取仓库默认权限。
- `release.yml:52–54`
```yaml
permissions:
  contents: write
  actions: read
```
  施加到 `preflight` / `gate-ci` / `build` / `release` **全部四个 job**；但只有 `release` 需要写。
- `f11qa.yml:745` / `:751`
```yaml
            gh pr comment ${{ github.event.pull_request.number }} --body "$msg" 2>$null
        env:
          GH_TOKEN: ${{ github.token }}
```
  ⇒ 该 job 实际需要 PR 写权限（comment）。

**数据流与可达性**
`GITHUB_TOKEN` 通过 `env:` 传递（**未**直接插进脚本文本）——这一面是合规的。
但权限面过大：任一 step 被攻陷（例如 A-01）后，token 的能力等于仓库默认权限。
另注：`f11qa` 在 `pull_request` 上运行（`f11qa.yml:77–78`）⇒ **fork PR 的代码会在 CI 里被执行**；
所幸没有 `pull_request_target` / `workflow_run` / `issue_comment` 这类高危触发器（已核查，见 §4），
且 fork PR 的 `GITHUB_TOKEN` 由 GitHub 自动降为只读。

**修复建议**：`f11qa.yml` 顶层 `permissions: {contents: read}`；只在需要 comment 的 step 上单独提权（注意：
fork PR 上 comment 本就不可用，应改为「写进 job summary」而非提权）。
`release.yml` 把 `contents: write` 下沉到 `release` job。

### 3.5 A-05 —— blargg ROM 无校验下载（Medium）

**证据**
`scripts/download_blargg_roms.ps1:24`
```powershell
$BaseRaw = "https://raw.githubusercontent.com/christopherpow/nes-test-roms/master"
```
`:367–377`（缓存判定只看大小）
```powershell
    if (Test-Path $destPath) {
        $size = (Get-Item $destPath).Length
        if ($size -gt 256) { ... $ok++; continue }
```
`:379–390`
```powershell
        Invoke-WebRequest -Uri $srcUrl -OutFile $destPath -ErrorAction Stop
        $size = (Get-Item $destPath).Length
        if ($size -gt 256) { ... } else { ... "may be an HTML redirect"; Remove-Item $destPath -Force; $fail++ }
```
`:405–408`（失败**只告警**，不改变退出码）
```powershell
if ($fail -gt 0) {
    Write-Host "Some ROMs could not be downloaded."
    Write-Host "Manual download: https://github.com/christopherpow/nes-test-roms"
}
```

**数据流与可达性**
`raw.githubusercontent.com/.../master` ⇒ **可变分支**；内容与本仓无任何绑定。
「校验」只有 `size > 256` ⇒ 一个 300 字节的 HTML 页面或被替换的 `.nes` 都能通过。
这些字节随后被 CI 的 `f11qa_blargg_runner.exe` 通过 `LoadGame` 送进模拟器 ⇒ 进入**文件解析器**的攻击面。
下载失败**不会**让 CI 变红（脚本尾部无 `exit 1`）⇒ 供应链异常不会被门禁捕获。

**可利用前提分类**：**需 CI 触发** + 镜像仓被投毒。

**修复建议**：改用 `tests/fixtures/blargg_manifest.json` 中固化的 SHA-256 逐文件比对；
把 `master` 换成固定 commit SHA 的 raw URL；脚本尾部 `if ($fail -gt 0) { exit 1 }`。

### 3.6 A-06 —— ROM 镜像信任模型（Medium）

**证据**
`tests/fixtures/f11qa_mirror_pin.json:3–5`
```json
  "mirror_repo": "https://github.com/Laffinty/f11qa-rom-mirror",
  "mirror_ref": "v1.8.0-mirror",
  "mirror_commit_sha": "d50a7691ad4792cc8c4d9b8ab2b0a903d096d8aa",
```
`scripts/fetch_roms_from_mirror.py:110–116`
```python
    if tag_exists:
        log(f"[snapshot] cloning tag {ref} from {pin['mirror_repo']}...")
        clone_args = git_base + ['clone', '--depth=1', '--branch', ref, ...]
```
`:148–180`（`SHA256SUMS.txt` 校验）
```python
    sums_file = snapshot_dir / 'SHA256SUMS.txt'
    ...
    for rel, expect in sums.items():
        h = hashlib.sha256(f.read_bytes()).hexdigest()
        if h == expect: ok += 1
        else: bad.append(...)
```
`:374–391`（**整棵 blargg 树复制，不做逐文件哈希校验**）
```python
        for src in sorted(blargg_src.rglob('*')):
            if not src.is_file(): continue
            rel = src.relative_to(blargg_src)
            dst = blargg_dst / rel
            shutil.copy2(src, dst)
```

**数据流与可达性**
- pin 文件**同时**钉了 `mirror_ref`（tag）与 `mirror_commit_sha`，但脚本在 tag 存在时**优先用 tag**（L110–116），
  钉死的 commit SHA 只在 tag 不存在时才用（L117–135）。⇒ 一枚可被重打的 tag 即可改变 ROM 内容。
- `SHA256SUMS.txt` **取自同一个快照** ⇒ 校验只证明「快照自洽」，不构成独立信任根。
  这是「同源自证」问题，不是实现 bug，但必须写进风险台账。
- blargg 树的复制路径**完全不做哈希比对**（且 `verify_sha256sums` 只遍历清单里列出的文件，
  **不检查**清单之外的文件是否存在）⇒ 快照里多出的文件会被静默落进 `tests/fixtures/blargg/`。

**可利用前提分类**：**需 CI 触发** + 镜像仓/tag 被投毒。

**修复建议**：以 `mirror_commit_sha` 为唯一检出点（tag 仅作存在性探测）；把期望哈希固化进本仓 fixture 文件
（不依赖镜像自带的清单）；blargg 树逐文件比对哈希。

### 3.7 A-07 —— 制品无签名/校验和/attestation（Medium）

**证据**
`.github/workflows/release.yml:293–299`
```yaml
      - name: Upload package
        uses: actions/upload-artifact@v4
        with:
          name: release-zip
          path: fceux11-v*-windows-amd64.zip
          if-no-files-found: error
          retention-days: 7
```
`:310–313`
```yaml
      - uses: actions/download-artifact@v4
        with:
          name: release-zip
          path: artifacts
```
`:376–378`
```yaml
          upload_url="https://uploads.github.com/repos/${REPO}/releases/${rel_id}/assets?name=${asset}"
          curl -sS -f -X POST "${auth[@]}" -H "Content-Type: application/zip" --data-binary "@${zip}" "$upload_url" > upload.json
```
全仓 `.github/workflows/*.yml` 搜索 `attest|checksum|sha256|provenance|cosign|gpg` ⇒ **0 命中**。

**数据流与可达性**
zip 在 `build` job 生成 → `upload-artifact` → `release` job `download-artifact` → 直接 `curl` 上传为 Release 附件。
两个 job 之间**没有 digest 核对**；发布后**没有** SHA-256 文件、没有签名、没有 attestation ⇒ 用户无法独立验证下载到的字节。
`build` job 内确实做了强门禁（`ctest` 严格模式、布局断言、`--version` 冒烟），但这些都发生在**同一个 job 内**，
无法覆盖「artifact 传输 / 上传」环节。

另注：`:338` `zip=$(ls artifacts/*.zip)` 假定恰好一个 zip；多文件时 `zip` 变量会含换行，随后 `"$zip"` 引用会失效（健壮性问题，非安全）。

**可利用前提分类**：**需维护者权限**（发版）才产生窗口；风险体现为**下游用户无法验证**。

**修复建议**
1. `build` job 内 `Compress-Archive` 后立即 `Get-FileHash ... -Algorithm SHA256` 并写入 `SHA256SUMS.txt`，随 zip 一起发布。
2. `release` job `download-artifact` 后比对 `actions/upload-artifact` 输出的 `artifact-digest`（v4 提供）。
3. 引入 `actions/attest-build-provenance`，并在 Release 正文给出 `gh attestation verify` 命令。

### 3.8 A-08 —— `setup_vcpkg.ps1` 下载并执行远端代码（Medium）

**证据**
`scripts/setup_vcpkg.ps1:23–39`
```powershell
if (-not (Test-Path $VcpkgExe)) {
    Write-Host "[STEP 1] Cloning vcpkg repository..."
    if (Test-Path $VcpkgRoot) {
        Push-Location $VcpkgRoot
        git pull                       # ← L30 无 commit 固定
        Pop-Location
    } else {
        git clone https://github.com/microsoft/vcpkg.git $VcpkgRoot   # ← L33 默认分支
    }
    Write-Host "[STEP 2] Bootstrapping vcpkg..."
    Push-Location $VcpkgRoot
    .\bootstrap-vcpkg.bat             # ← L38 直接执行刚下载的脚本
    Pop-Location
}
```
`:47–48`
```powershell
    & $VcpkgExe install --triplet $Triplet qtbase:x64-windows sdl2:x64-windows libarchive:x64-windows zlib:x64-windows liblzma:x64-windows
```
（安装的端口清单与 `vcpkg.json` **不一致**：缺 `qttools`、`benchmark`、`fmt`、`tl-expected`；且用 `:x64-windows` 形式而非 manifest 模式。）

**数据流与可达性**
下载 → 执行 `bootstrap-vcpkg.bat`（会下载并运行 vcpkg 的二进制）⇒ **典型的「下载即执行」**。
`git pull` 会把本地 checkout 拉到上游最新 ⇒ 即使曾经固定过 commit 也会被推着走。
脚本**未进入 CI**（`grep` 全仓 workflow：无 `setup_vcpkg`）⇒ 属手工维护者工具。

**可利用前提分类**：**需维护者权限**（手工执行）。

**修复建议**：`git clone --depth 1 && git checkout <commit-sha>`；`git pull` 改为显式 `fetch + checkout <sha>`；
执行 `bootstrap-vcpkg.bat` 前校验其 SHA-256；端口安装改为 `vcpkg install --triplet x64-windows`（走 manifest，版本由
`vcpkg.json` + `builtin-baseline` 决定）。

### 3.9 A-09 —— 打包 DLL 无白名单（Medium）

**证据**
`scripts/copy_dependencies.ps1:176–209`
```powershell
for ($iter = 0; $iter -lt 10; $iter++) {
    $roots = @($ExecutablePath) + @(Get-ChildItem $OutputDir -Recurse -Filter *.dll | ForEach-Object { $_.FullName })
    ...
    foreach ($d in $need) {
        $src = Join-Path $vcpkgBin $d
        if (Test-Path $src) {
            Copy-Item $src -Destination (Join-Path $OutputDir $d) -Force
```
`:268–271`（唯一的把关：只查「未解析」）
```powershell
if ($missing.Count -gt 0) {
    throw ("Unresolved DLL dependencies: " + ($missing -join ", ") + ...)
}
```
对照 `DLL_DEPENDENCIES.md` 的清单（`Qt6Core.dll` … `libcrypto-3-x64.dll`，L36–80）与
`vcpkg.json` 的依赖（`qtbase`/`qttools`/`sdl2`/`libarchive`/`zlib`/`liblzma`/`benchmark`/`fmt`/`tl-expected`）。

**数据流与可达性**
打包集合 = **PE 依赖闭包 ∩ vcpkg bin 目录**。清单是「快照式文档」，脚本是「事实来源」，二者**没有交叉核对**。
后果：① 任何多出来的 vcpkg DLL（例如某个端口顺带引入的 openssl、或被污染的 bin 目录内容）会被**静默**打进发布包；
② `DLL_DEPENDENCIES.md` 与实际包内容可能长期不一致（文档 L7–10 明确声称「vcpkg 依赖集自 v1.15 未变」，已随时间漂移的风险）。

**可利用前提分类**：**需 CI 触发**（污染 vcpkg 二进制缓存/安装树）或**需维护者权限**（本地打包环境被污染）。

**修复建议**：维护 `expected-dlls.txt`（与 `DLL_DEPENDENCIES.md` 同源），打包后逐项比对「多出/缺失」并使打包失败；
把实际集合回写文档。

### 3.10 A-10 —— `build.rs` 执行 PATH 上的 `cbindgen.exe`（Medium）

**证据**
`src/rust/build.rs:172–193`
```rust
fn find_cbindgen() -> String {
    // Try CARGO directory first
    if let Ok(cargo) = env::var("CARGO") {
        let cargo_path = Path::new(&cargo);
        if let Some(bin_dir) = cargo_path.parent() {
            let candidate = bin_dir.join("cbindgen.exe");
            if candidate.exists() { return candidate.to_string_lossy().to_string(); }
        }
    }
    // Fallback: try PATH
    if let Ok(path_var) = env::var("PATH") {
        for dir in path_var.split(';') {
            let candidate = Path::new(dir).join("cbindgen.exe");
            if candidate.exists() { return candidate.to_string_lossy().to_string(); }
        }
    }
    panic!("cbindgen.exe not found. Install with: cargo install cbindgen");
}
```
`src/rust/Cargo.toml:123–124`
```toml
[build-dependencies]
cbindgen = "0.29.3"
```
`src/rust/build.rs:701–703`（写回源码树）
```rust
    let final_path = format!("{}/fceux11_rust.h", crate_dir);
    let tmp_path = format!("{}/fceux11_rust.h.tmp", crate_dir);
    fs::write(&tmp_path, &output).expect("Failed to write merged header");
```

**数据流与可达性**
① `CARGO` 指向的是 **cargo.exe 本身**（如 `~/.cargo/bin/cargo.exe`），其父目录是 **`~/.cargo/bin`** ——
   即**用户手工 `cargo install` 的工具目录**，而**不是** cargo 为 build-dependency 编译出的
   `target/.../build/cbindgen-<hash>/build-script-build` 里的那份。于是：
   - 钉住的 `cbindgen = "0.29.3"` **可能根本没被使用**（构建不可复现，版本随本机 PATH 漂移）；
   - 任何放在 `~/.cargo/bin` 或 PATH 前段的 `cbindgen.exe` 都会被**执行**（8 次 `Command::new`，见 L13/29/45/61/77/93/109/125）。
② 生成头写进**源码树** `src/rust/fceux11_rust.h`（`crate_dir`）。该文件被 C++ 侧 14 个 TU 直接 `#include`。
   若 ninja 不跟踪该生成头（AGENTS.md 已有此坑记录），**仓内被篡改的 `fceux11_rust.h` 可能直接进入编译**，
   而 `build.rs` 只在 `.rs` 变化时重跑（`rerun-if-changed` 列表见 L153–169，**不含 `fceux11_rust.h` 自身**）。

**可利用前提分类**：**需维护者权限 / 需 CI 环境被污染**（PATH 污染 或 直接改仓内生成头）。

**修复建议**：改用 build-dependency 提供的 cbindgen：cargo 会把 build-dependency 的二进制放在
`OUT_DIR` 旁边，可通过 `env!("OUT_DIR")` 上溯定位，并**校验其版本 == 0.29.3** 后再执行；
或完全移除外部可执行文件依赖（改由 `build.rs` 直接生成）。
同时把 `cargo:rerun-if-changed=fceux11_rust.h` 加入 L153 之后的列表，并考虑**不把生成头入库**
（改为入 build 目录）。

### 3.11 A-16 —— `genGitHdr.bat`（Low）

**证据**
`scripts/genGitHdr.bat:2–7,17`
```bat
set OUTPUT_DIR=%1
set OUTPUT_FILE=%OUTPUT_DIR%/fceux_git_info.cpp
git config --get remote.origin.url > git_url.txt
git rev-parse HEAD > git_rev.txt
set /P GIT_URL=<git_url.txt
...
echo #define FCEUX_GIT_URL "%GIT_URL%" >> %OUTPUT_FILE%
```
调用点：`src/CMakeLists.txt:816–819`
```cmake
add_custom_command( 
	OUTPUT ${CMAKE_CURRENT_BINARY_DIR}/fceux_git_info.cpp  
	COMMAND  ${CMAKE_SOURCE_DIR}/scripts/genGitHdr.bat  ${CMAKE_CURRENT_BINARY_DIR} 
	VERBATIM )
```

**数据流与可达性**
`%1` 未加引号 ⇒ 构建目录含空格即失效（构建失败，非安全问题）。
`GIT_URL` 来自本仓 git 配置 ⇒ 需要控制 remote 配置（维护者级）。但 cmd 的 `echo %GIT_URL%` 会在**替换阶段**
解释 `&`/`|`/`>` 等元字符 ⇒ 若 URL 含 `&`，后续内容会被当作命令执行；且写入 C++ 源码时未转义 `"` 与 `\`
⇒ 可污染生成的 `.cpp`（编译期注入）。
另注：`git_url.txt` / `git_rev.txt` 写在**当前工作目录**（build 目录），无害。

**可利用前提分类**：**需维护者权限**（改 git remote）。

**修复建议**：`set "OUTPUT_DIR=%~1"`；对 URL 做白名单过滤（`[^A-Za-z0-9:/._-]`）；或改由 `build.rs`/CMake `execute_process`
直接读取并转义。

### 3.12 A-12 —— 归档 `fceux-server` 的内存安全与认证缺陷（现状：Info；若启用则 High）

**前提核对（先答「是否参与构建」）**
- `grep -r 'fceux-server|fceux_server|server\.cpp|archived'` 全仓 `CMakeLists.txt` ⇒ **0 命中**。
- `src/CMakeLists.txt` 的源文件清单是**显式枚举**（`set(SRC_CORE` L160、`set(SRC_BOARDS` L248、`set(SRC_UTILS` L447、
  `set(SRC_DRIVERS_COMMON` L462、`set(SRC_DRIVERS_QT` L477、`set(SRC_DRIVERS_NULL` L701），
  **无 `file(GLOB)`**（唯一的 GLOB 在 `src/rust/CMakeLists.txt:55`，作用域是 `src/rust/src|crates`）⇒
  `src/archived/fceux-server/server.cpp` **不会**被编译进任何目标。
- `scripts/copy_dependencies.ps1` 只打包 `dist` 下的 exe/DLL/许可 ⇒ 该服务端**不随发布包分发**。

**缺陷 1（内存安全）：`NickUnique()` 花括号缺失 ⇒ 越界读 + 空指针解引用**
`src/archived/fceux-server/server.cpp:458–470`
```cpp
static int NickUnique(ClientEntry *client)
{
	int x;
	GameEntry *game = (GameEntry *)client-> game;

	for(x=0; x<game->MaxPlayers; x++)
		if(game->Players[x] && client != game->Players[x])

	if(!strcasecmp(client->nickname, game->Players[x]->nickname))
		return(0);

	return(1);
}
```
`for` 循环体只有 `if(...)`（无花括号），紧跟的 `if(!strcasecmp(...))` **在循环之外**：
循环结束后 `x == game->MaxPlayers` ⇒ `game->Players[x]` **越界读**（数组只有 4 个元素，`MaxPlayers` 可为 4 ⇒ 读 `Players[4]`），
再对其 `->nickname` 解引用 ⇒ 空/野指针读。
**可达性**：远程 —— 登录时若客户端提供了昵称即走到该路径（`server.cpp:389–397`），
且 `NickUnique` 在**任何昵称**下都会被调用 ⇒ **未认证的远程客户端**即可触发。
（在 `MaxPlayers` 未满、`Players[MaxPlayers]` 为 NULL 的常见情形下即为空指针解引用 ⇒ 崩溃/DoS。）

**缺陷 2：`MakeMPS()` 缓冲区前越界读**
`server.cpp:212–233`
```cpp
static uint8 *MakeMPS(ClientEntry *client)
{
	static uint8 buf[64];
	uint8 *bp = buf;
	...
	if(*(bp-1) == ',') bp--;      // ← bp == buf 时读 buf[-1]
```
当没有任何 `game->Players[x] == client` 匹配时 `bp == buf` ⇒ 读 `buf[-1]`（栈外一字节）。

**缺陷 3：认证弱**
`server.cpp:363–368`
```cpp
					if(ServerConfig.Password)
					if(memcmp(ServerConfig.Password,sexybuf,16))
					{
						TextToClient(client,"Invalid server password.");
						throw(1);
					}
```
口令以 **MD5** 摘要在**明文 TCP** 上传输 ⇒ 抓包即得可直接重放的摘要；
MD5 不是合格的 KDF（快、无盐）⇒ 弱口令可离线爆破。
`server.cpp:840` `sockin.sin_addr.s_addr = INADDR_ANY;` ⇒ 默认监听所有网卡。

**缺陷 4：`LoadConfigFile` 的「配置完整性」判定写错**
`server.cpp:149` `if(~0 == (ServerConfig.Port & ServerConfig.MaxClients & ServerConfig.ConnectTimeout & ServerConfig.FrameDivisor))`
—— 用**按位与**代替「全部等于 ~0」，逻辑上不等价（任一项为 0 时按位与即 0 ⇒ 误判为「不完整」并退出）。
`sscanf(buf,"%*s %as",&pass)`（L130）用了 GNU 扩展 `%as`（非标准 C，MSVC 不支持）。

**严重级别判定**：**现状 Info**（不构建、不分发）；**若有人把它编译并上线，则为 High**（远程未认证可触发内存破坏）。
**可利用前提分类**：**需维护者主动部署该历史服务端**（当前无此路径）。

**修复建议**：该代码是上游 FCEUX 的历史遗留（见 A-19）。既然本仓已不构建它，
**建议直接删除 `src/archived/fceux-server/`**（连同 3 个 tar 归档），或在目录内放 `README.SECURITY` 明确警示
「未经审计，禁止部署」。若要保留，至少修 `NickUnique` 的花括号、`MakeMPS` 的 `bp-1` 越界、
把口令换成 PBKDF2/bcrypt + TLS、口令改用 `memcmp` 恒定时间比较。

### 3.13 A-19 —— 归档成员与工作树一致性核对（已核查通过）

**只列归档成员（`tar -tzf/-tjf`，未解包执行）**
```
fceu-server-0.0.4.tar.gz  : fceu-server-0.0.4/{AUTHORS,COPYING,Makefile,README,fceu-server.conf,md5.cpp,md5.h,server.cpp,throttle.cpp,throttle.h,types.h}
fceu-server-0.0.5.tar.gz  : fceu-server-0.0.5/{AUTHORS,ChangeLog,COPYING,Makefile,README,fceu-server.conf,md5.cpp,md5.h,server.cpp,throttle.cpp,throttle.h,types.h}
fceunetserver-0.0.3.tar.bz2: net/{server.cpp,md5.cpp,throttle.cpp,Makefile,types.h,md5.h,throttle.h,standard.conf,README,COPYING}
```
⇒ **成员全部是预期的源码/文档，无可执行文件、无脚本、无隐藏条目**。

**工作树 ↔ 0.0.5 tarball 逐成员 SHA-1（`git hash-object`）**
| 文件 | tar | 工作树 | 结论 |
|---|---|---|---|
| `AUTHORS` / `md5.cpp` / `md5.h` / `throttle.cpp` / `throttle.h` / `types.h` / `ChangeLog` | 同哈希 | 同哈希 | **逐字节一致** |
| `COPYING` | `5b6e7c66…` | `d159169d…` | 不同（工作树用本仓 GPL 正文；上游 COPYING 长度同为 18092，内容排版不同） |
| `README` | `8e8822ec…` | `a398a522…` | 不同 |
| `server.cpp` | `3c0b27ef…` | `e28531f7…` | 不同（+348 字节） |

**`server.cpp` 差异定性**（逐行集合比对，因缩进 tab→空格导致集合差不可直接读，改为**语义差异定位**）：
工作树版本相对 0.0.5 多了 4 处**可移植性补丁**，且只有这 4 处：
```
+ #include <sys/param.h>
+ #include <errno.h>
+ #define DEFAULT_CONFIG "/etc/fceux-server.conf"      （0.0.5 为 "/etc/fceu-standard.conf"）
+ #if defined (__APPLE__) || defined (BSD)              （MSG_NOSIGNAL / SOL_TCP 兼容）
+ #define MSG_NOSIGNAL SO_NOSIGPIPE
+ #define SOL_TCP IPPROTO_TCP
+ #endif
```
⇒ 与「上游 FCEUX 对 fceu-server 的历史移植补丁」一致，**不含任何后门行为**（无外连、无 exec、无隐藏分支）。
且整个快照已与上游 `2e24cb15c77b` blob 一致 ⇒ 该差异属上游自身。

**0.0.4 与 0.0.3 的 `server.cpp` 与工作树亦不同**（`76ef30d6…` / `d8bc76a0…`）——它们是更早的历史版本，符合预期。

---

## 4. 逐项「已核查未发现 / 不适用」清单

| 检查项 | 结论 | 排除理由与所查位置 |
|---|---|---|
| `add_subdirectory` 引入外部内容 | **已核查未发现** | 全仓 4 个 `CMakeLists.txt`：`CMakeLists.txt:308,312`（`src`/`tests`）、`src/CMakeLists.txt:763`（`rust`）——**全是本仓目录** |
| `option()` 语义 | **已核查未发现风险** | `CMakeLists.txt` 共 9 个 `option()`（L100/101/144/158/159/165/177/186/226/227），全部为构建开关，无外部语义 |
| `execute_process` | **已核查未发现** | 全仓仅 `src/rust/CMakeLists.txt:17–22`：`rustup target list --installed`（只读探测已安装 target，输出被 `string(FIND)` 校验） |
| `add_custom_command` / `add_custom_target` | **已核查未发现外部内容** | `CMakeLists.txt:326`（cppcheck lint，`find_program` 得到的本地可执行文件）；`src/CMakeLists.txt:816`（仓内 `genGitHdr.bat`）；`src/rust/CMakeLists.txt:59`（`cargo build`）——均不下载 |
| `file(DOWNLOAD|COPY|ARCHIVE_EXTRACT)` | **已核查未发现** | 全仓 CMakeLists 中 `file(` 仅 `src/rust/CMakeLists.txt:55`（`GLOB_RECURSE`）与 `tests/CMakeLists.txt:1123–1133`（`TO_NATIVE_PATH`/`get_filename_component`） |
| `FetchContent` / `ExternalProject` | **已核查未发现** | 全仓 CMakeLists 0 命中 |
| 网络构建步骤 | **已核查未发现**（唯一待验证项 A-17） | CMake 侧 0 命中；Rust 侧唯一候选是 `mlua` 的 `vendored` 特性 → `lua-src`/`luajit-src` 的构建期下载（见 A-17） |
| 安装规则写系统目录 | **不适用（不存在安装规则）** | 全仓 CMakeLists `install(` **0 命中** ⇒ 没有 `install()` 目标，构建/打包不可能写 `C:\Program Files` 等系统目录。唯一的写操作发生在 `dist/`（工作区）与 `vcpkg_installed/` |
| `pull_request_target` / `workflow_run` / `issue_comment` 触发器 | **已核查未发现** | `f11qa.yml:65–79` 仅 `push`/`pull_request`/`workflow_dispatch`；`release.yml:36–37` 仅 `workflow_dispatch`；`pages.yml:8–14` 仅 `push`/`workflow_dispatch` |
| `run:` 中插值 `${{ github.event.* }}` / 矩阵值 | **已核查未发现（PR 事件上下文）** | `f11qa.yml` 中 `${{ github.event.* }}` 仅用于 `if:` 条件（L451/483/501/530/567/727 的 `github.event_name == 'pull_request'`）与 `github.event.pull_request.number`（L745，**纯数字**，且以参数形式传入 `gh`，非 shell 拼接）；`f11qa.yml` 无 `strategy.matrix` |
| `run:` 中插值其他不可信内容 | **已发现 ⇒ A-02 / A-03** | `release.yml:79,150`；`f11qa.yml:455,505` |
| `permissions:` 最小化 | **部分不合规 ⇒ A-04 / A-11** | `pages.yml:16–19` **合规**（`contents: read` + `pages: write` + `id-token: write`，最小集）；`release.yml:52–54` 过宽；`f11qa.yml` 缺失 |
| `GITHUB_TOKEN` 泄露面 | **已核查未发现注入/泄露** | 全仓 workflow 中 token **只经 `env:` 传入**（`release.yml:148,326`；`f11qa.yml:751`），**未**出现在 `run:` 的脚本文本里；无 `echo $TOKEN` 类打印 |
| 缓存投毒 | **低风险 ⇒ A-13** | 4 个 cache key（`vcpkg-<hashFiles vcpkg.json>`、`rust-f11qa-<toolchain>-<hashFiles Cargo.lock>`、`f11qa-roms-<hashFiles pin+script>`、`blargg-roms-<hashFiles script>`）内容哈希均取自**本仓文件** ⇒ PR 无法通过改 key 投毒；但 `restore-keys` 前缀过宽，且 `~/.cargo/git`（本仓**无** git 依赖）被缓存 |
| artifact 在发布前验证 | **部分 ⇒ A-07** | `build` job 内有强验证（ctest 严格模式、4 项布局断言、VC runtime 断言、`--version` 冒烟，见 `release.yml:227–284`）；**缺**跨 job 的 digest 核对与发布后签名 |
| release 的 SHA-256 / 签名 / attestation | **已核查未发现 ⇒ A-07** | 全仓 workflow 搜索 `attest|checksum|sha256|provenance|cosign|gpg` = 0 命中 |
| 脚本的下载 / 哈希校验 | **部分不合规 ⇒ A-05 / A-06** | `fetch_roms_from_mirror.py` 有自洽 SHA-256 校验（L148–180）；`download_blargg_roms.ps1` **无哈希校验**（仅 size>256）；`tools/fetch_gbatek.ps1` 下载 GBATEK HTML 到 gitignored 的 `.zcode/`（仅文档参考、不入库） |
| 命令拼接（cmd / PS 引号注入） | **已核查未发现** | `scripts/**` 中 `cmd /c` 仅 4 处且参数均为**本仓固定路径或 VS 安装目录**（`copy_dependencies.ps1:82` 注释、`do_build.ps1:87`、`archive/check_patches.ps1:5`、`archive/_build_asan.ps1:35`）；`Start-Process` 3 处（`train_pgo.ps1:61`、`repro/lua_gui_yield_repro.ps1:72`、`archive/*`）参数为本地路径 |
| `Invoke-Expression` | **已核查未发现注入** | 唯一命中 `scripts/archive/simulate_ci_checks.ps1:12`，其 `$Cmd` 全部是**脚本内字面量**（三个 `{...}` script block），无外部输入 |
| 临时文件处理 | **已核查未发现** | `copy_dependencies.ps1` 只写 `dist/`；`train_pgo.ps1:47–49,83–88` 对 `fceux.cfg` 做「备份→改写→还原」，且用 `Join-Path` + `Copy-Item`；`fetch_gbatek.ps1` 临时文件在 `$env:TEMP` 语义下且失败即删 |
| 凭据处理（DEEPL / GOOGLE key） | **已核查未发现泄露 ⇒ A-20** | `i18n_translate.py:201,206` 从环境变量读取；`:154` 用 `Authorization` 头（不走 URL/query，避免 key 进日志）；全仓正则扫描无真实 key |
| 路径拼接穿越 | **已核查未发现** | `fetch_roms_from_mirror.py` 的落盘一律取 `Path(...).name`（basename，L271/L293）或 `relative_to(snapshot_dir)`（L245/L296/L386）⇒ 无 `..` 穿越；`copy_dependencies.ps1` 的目标名来自 PE 依赖正则 `^[\w\-\.]+\.dll$`（L94），不含路径分隔符 |
| Cargo 依赖来源 | **已核查未发现** | `Cargo.lock`（v4，38963 B）内 **`source =` 仅一种取值**：`registry+https://github.com/rust-lang/crates.io-index`；**无 git 依赖**、**无外部 path 依赖**（全部 `path = "crates/..."` 指向本仓） |
| Cargo 版本锁定 | **已核查通过** | `Cargo.lock` 存在且全部条目带 `checksum =`（例：`lua-src 547.0.0` → `1edaf29e…`、`luajit-src 210.5.12+a4f56a4` → `b3a8e796…`）；`serde`/`serde_json`/`rtrb` 的 semver 范围由 lock 固定 |
| typosquat 风险 | **已核查未发现明显异常** | 依赖名单逐项核对：`serde`/`serde_json`/`serde_core`/`serde_derive`/`serde_with`/`serde_spanned`（serde 家族）、`mlua`/`mlua-sys`/`lua-src`/`luajit-src`、`rtrb`、`cbindgen`、`clap`/`clap_builder`/`clap_lex`、`proc-macro2`/`quote`/`syn`、`toml*`、`windows-*`、`parking_lot`/`lock_api`、`flate2`/`miniz_oxide`/`crc32fast`、`uuid`、`chrono`/`jiff`、`png`/`base64`/`md5`/`hex`/`bs58`/`schemars`/`tempfile`/`diff`/`pretty_assertions` 等——均为 crates.io 上真实存在的知名 crate；`luajit-src` 的版本串 `210.5.12+a4f56a4` 带 build metadata（上游刻意标记的 LuaJIT 修订），非仿冒形态 |
| `build.rs` 写文件到源码树 | **已核查 ⇒ 确会写 ⇒ A-10** | `build.rs:12,28,44,60,76,92,108,124`（各 crate 头 → `{crate_dir}/target/`）+ `:701–703`（合并头 → `{crate_dir}/fceux11_rust.h`，即**源码树**）。`src/rust/CMakeLists.txt:47` 也把 `${CMAKE_CURRENT_SOURCE_DIR}/fceux11_rust.h` 声明为 custom command 的 OUTPUT |
| `fceux-server` 是否参与构建 | **已核查 ⇒ 不参与** | 见 §3.12 前半段（0 处 CMake 引用 + 显式源文件清单 + 无 GLOB） |
| 归档与工作树一致性 | **已核查 ⇒ 一致（仅可移植性补丁）** | 见 §3.13（A-19） |
| 打包 DLL 是否可能超出预期 | **可能 ⇒ A-09** | `copy_dependencies.ps1:196–207` 按 PE 依赖闭包从 vcpkg bin 取，无白名单 |
| `COPYRIGHT_AUDIT` 声明与实际是否一致 | **抽样一致 ⇒ A-22** | 抽样 8 个 C 桶文件均确带自有许可文本；`emu2413.c` 确无文本，与 §6.5 的「许可随 readme 传播」声明吻合。**注意**：`COPYRIGHT_AUDIT.md:1102–1103` 仍写「wired into `ci.yml`」，而 `ci.yml` 已于 v2.0.9 删除（门禁实际在 `f11qa.yml:156–157`）⇒ A-15 |
| `.gitmodules` / 子模块 | **不适用** | 仓库无 `.gitmodules`；但 workflow 仍写 `submodules: recursive`（`f11qa.yml:119`、`release.yml:166`）⇒ 无害但多余 |

---

## 5. 覆盖文件清单（本次实际读取 / 扫描的文件）

```
CMakeLists.txt
cmake/triplets/x64-windows.cmake
src/CMakeLists.txt
src/rust/CMakeLists.txt
tests/CMakeLists.txt                （grep 面）
.github/workflows/f11qa.yml
.github/workflows/release.yml
.github/workflows/pages.yml
.github/pull_request_template.md     （目录枚举）
vcpkg.json
src/rust/Cargo.toml
src/rust/Cargo.lock
src/rust/build.rs
src/rust/crates/fceux11-lua/Cargo.toml
src/rust/crates/{f11qa,fceux11-core,fceux11-debug,fceux11-formats,fceux11-lua,
                 fceux11-mapper,fceux11-media,fceux11-utils,gba-core}/Cargo.toml
src/rust/tests/rom_tests/Cargo.toml
scripts/download_blargg_roms.ps1
scripts/fetch_roms_from_mirror.py
scripts/i18n_translate.py
scripts/copy_dependencies.ps1
scripts/check_release_gates.py
scripts/do_build.ps1
scripts/setup_vcpkg.ps1
scripts/train_pgo.ps1
scripts/genGitHdr.bat
scripts/archive/simulate_ci_checks.ps1
scripts/license_headers/third_party_whitelist.json
scripts/{analyze_blargg_results.ps1,check_menu_slots.py,check_simp_trad.ps1,
         extract_release_notes.py,generate_blargg_manifest.ps1,i18n_audit.py,
         i18n_coverage.ps1,i18n_release.ps1,i18n_update.ps1,lupdate_run.py,
         phase1_rename.py,phase2_build_tests_json.py,phase2_validate_tests_json.py,
         phase5_add_protocol.py,phase5_probe_routes.py,phase5_unify_rom_runner.py,
         phase6_fix_cfg_gates.py,phase8_add_vendor_state.py,phase8_generate_baseline.py,
         run_blargg_suite_oracle.py,run_matrix.ps1,build_full.bat,
         license_headers/{check.py,classify.py,stamp.py,manifest.json},
         mapper_audit/{gen_unif_board_codes.py,mapper_legacy_audit.py,README.md},
         repro/*.lua, repro/lua_gui_yield_repro.ps1, bench/alias_ab_bench.ps1}   ← grep 面
scripts/archive/**                                                        ← grep 面（100 文件）
tools/**                                                                  ← grep 面（16 文件）+ fetch_gbatek.ps1 全文
src/archived/fceux-server/{server.cpp, md5.cpp/h, throttle.cpp/h, types.h,
                            COPYING, README, AUTHORS, ChangeLog, fceux-server.conf}
src/archived/fceux-server/dist/{fceu-server-0.0.4.tar.gz,
                                fceu-server-0.0.5.tar.gz,
                                fceunetserver-0.0.3.tar.bz2}            ← 只列成员
tests/fixtures/f11qa_mirror_pin.json
tests/fixtures/blargg_manifest.json                                       ← 引用核对
DLL_DEPENDENCIES.md
COPYRIGHT_AUDIT.md
COPYRIGHT_AUDIT.csv
DERIVATIVE_WORK_NOTICE.txt                                               ← 目录枚举
```

---

## 6. 要点摘要（300 字以内）

**构建/CI/供应链线共 22 条发现，无 Critical，最高 2 条 High。**
两条 High 都在 CI 层：① 三个 workflow 里 24 处 `uses:` **无一固定到 commit SHA**，含 `lukka/get-cmake@latest`、`dtolnay/rust-toolchain@stable` 两个浮动引用 —— action 仓被投毒即可在 runner 上执行任意代码；② `release.yml` 把 `workflow_dispatch` 的 `inputs.version` 直接插入 bash **且校验晚于赋值**，在持有 `contents: write` 的 job 中构成命令注入（维护者级前提）。
Medium 集中在：供应链下载（blargg ROM 走可变 `master` 且**无哈希校验**、ROM 镜像以 tag 优先于钉死的 SHA、镜像自带的 SHA256SUMS 属同源自证）、发布制品**无签名/校验和/attestation**、`f11qa.yml` 缺 `permissions:` 块、`setup_vcpkg.ps1` 下载即执行远端 `.bat`、打包 DLL 无白名单、`build.rs` 执行 PATH 上的 `cbindgen.exe` 而非钉住的 build-dependency。
**已核查通过**：CMake 无 `FetchContent`/`ExternalProject`/`file(DOWNLOAD)`/**无 `install()` 规则 ⇒ 不可能写系统目录**；Cargo 依赖**全部来自 crates.io、无 git 依赖、lock 全带 checksum**；**无硬编码凭据**（DEEPL/GOOGLE key 走环境变量）；归档 `fceux-server` **不参与任何构建**、归档成员无隐藏文件、工作树与 0.0.5 tarball 的差异**仅可移植性补丁**（无后门）——但其代码本身存在 `NickUnique` 越界读/空指针解引用等内存安全缺陷与 MD5 明文口令认证弱点（当前不可达，一旦部署即 High）。
