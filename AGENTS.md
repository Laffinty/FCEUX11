# FCEUX11 — 接手须知

> 本文件是**入口**。第一次接触本仓库、或换人接手时先读这里，再进治理文档。
> 里面每条「坑」都是实际卡过一次才写下来的，不是预防性提醒。

## 仓库在做什么

FCEUX11 是 NES 模拟器。`wip2.0` 分支上并行着 **GBAEUX11 v2.0**：把一个 GBA 硬件核心接进来，
做成 `.gba` 可玩的第二台机，同时 **NES 侧必须零回归**（`108P / 12F`，grade B）。

## 分支

| 分支 | 用途 |
|---|---|
| `main` | 发布线 |
| `wip2.0` | **已合入 `main`，远端分支已删除**（2026-11-09 核实：`git ls-remote --heads origin` 只有 `main` 与 `wip203`；GBAEUX11 v2.0 的全部成果——`src/gba_load.cpp`、`src/rust/src/gba/*`、v2.0/v2.0.1 归档计划——都已在 `main` 上） |
| `wip203` | **已合入 `main`，远端分支已删除**（2026-11-12，PR #13 真合并；v2.0.3 全部成果——三段式收口 r6–r19、S4/S5、复现器清零——都已在 `main` 上）；计划见 `docs/history/plans/FCEUX11-v2.0.3_GBA卡带兼容性优化计划.md`（**已随 v2.0.3 发布归档**，r1–r20，内容冻结） |

## 治理文档（事实源）

| 文档 | 管什么 |
|---|---|
| `docs/history/plans/FCEUX11-v2.0_GBAEUX11构建计划.md` | **已收口归档（r57）**：范围、阶段编排（§八）、已知限制（§9.1）、**不变式（§十）**、变更记录（§十四 r1–r57）——历史与取证事实源，**内容冻结不再续写**；长尾承接见下方「长尾」节 |
| `docs/history/plans/FCEUX11-v2.0.1_GBAEUX11精度优化计划.md` | **已收口归档（用户裁决 2026-10-07）**：P0/线B/P4/线A/P3/P1 全部完成，**AGS 最终 30/33**；内容冻结不再续写。剩余 DMA DISPLAY START 与 DMA PRIORITY 两项 RE 见「长尾」节 |
| `docs/history/plans/FCEUX11-v2.0.3_GBA卡带兼容性优化计划.md` | **已收口归档（2026-11-12）**：GBA **卡带兼容性**线——「商用手写卡带跑不起来」类问题。三段式：**S1 可复现门禁**（自建最小夹具 + 探针改造）→ **S2 止血**（vendor 核 panic 改容错、SWI 兜底）→ **S3 修根因**（SWI `0x16–0x2A`、存档芯片模型、GPIO/RTC、ROM 窗口镜像）。§一 是**已确认根因的事实底座**（含被否证的两个假设，**别照着做**）；附录 A 是 GBATEK 位级格式取证基线。⚠️ 随 v2.0.3 发布整体收口（PR #13 已并入 `main`），**内容冻结**；GBA 线的长尾项见下方「长尾」节与 v2.0.4 计划 §六 |
| `docs/history/plans/FCEUX11-v2.0.4_残留精度与调试待办-构建计划.md` | **已收口归档（2026-11-15，r16）**：随 v2.0.4 发布整体收口——**20/22 项落地**（批 1/2/4/6 全清 + 批 3 的 V7；V12/V5 defer 转长尾；V8 完成 ⇒「A7 收益上限 ≈ 0」永久封口）。以下为在途期逐字档案（2026-11-12 立项并升格，工作分支 `wip204`，NES 侧）：：v2.0.2 残留 review 报告的逐条复核结论 + **V1–V8 逐项解决方案**（目标/现状坐标/步骤/验收/风险）。**不纳入 v2.0.4 的项目已按业主指令删除**（不进理由与历史见 git 历史与 review 报告）。⚠️ 关键前提：**这些精度项的判红体系收益 = 0**（advisory + 冻结基线 False）⇒ 决策依据是「用户可感 / 解锁 / 防呆 / 成本」。**2026-11-13 追记（r7）**：本计划已追加**批 4/5/6 = V9–V25**（内存安全/线程安全/mapper 正确性/输入正确性面，由 `docs/history/plans/FCEUX11-v2.0.4_追加.md` 逐条核验后并入；原稿 12 项中 7 项属实 / 5 项部分属实，核验中**新发现 V24 / V25**；⚠️ **原稿有 15 处坐标与事实偏差，以主计划 §二 各节末的「文档偏差」为准，别照原稿做**；**r8 追记：V3 / V4 / V9 / V24 已落地**（批 2 全清 + 批 4 的两项），门禁 `ctest -LE perf` **36/36** + 六条 Rust 锁测试全绿（`fceux11-utils` 51/0 为 V24 新增）；**r9 追记（2026-11-14）：第一梯队四项落地——V11（VRC7 读档悬空指针）/ V13（AVI 四索引 atomic）/ V15（JSreturn 原子转移）/ V19（GUID C++ 兜底 + `guid_test` 入门禁 36→37）**，V9 变异体实跑闭合（6145/8192 越界与数值推导逐字一致），门禁 `ctest -LE perf` **37/37** + 六条 Rust 锁测试全绿（与 r8 基线逐字一致）；⚠️ V19 的关键发现：**单腿变异测不出 C++ 半边**（双层零化互相掩盖）⇒ 变异验证须双腿齐拆；**r10 追记（2026-11-14）：V9 两条尾巴全清**——业主人工下载 nesdev 材料，#851 复现 ROM（mapper218bad.nes，SHA256 `efed56a8…`）在修复版装载 + 600 帧无崩溃，真 ROM 变异体在本仓布局为**静默损坏**非段错误（布局无关越界证明由 mapper_load_test 承担）+ V6 信源取证（wiki `Standard controller` 只记 **bit2**，`Famicom microphone` 独立页不存在，「位 2/3」定性未证实；材料在 `Research_only/w204/`，gitignored）；**r11 追记（2026-11-14）：批 1 全清（V6 落地）+ V25/V22/V23 落地 + V14 上半**——追加批 9/14 + V14 半，门禁 `ctest -LE perf` **38/38**（V6 锁入门禁）+ Rust 七条全绿（debug 94/0、lua 54/0 首次入门禁）；⚠️ 行为变更两处：V23 非 FDS 卡带 `.cdl` 输出改变（与上游一致化）、V6 按住麦克风时每次 $4016 读 bit2=1（旧为逐读交替）；**r12 追记（2026-11-14）：V14 全清（CDL 下半 atomic 化）+ V7 profiler 菜单 + V16/V20 批 6 全清**——追加批 **12/14**（余 V10/V12）、批 3 首项 V7 ✅，总进度 18/22；门禁 `ctest -LE perf` **39/39**（xstring_test 入门禁）+ formats **154/0**；V10 前置就绪（13 张金标全在影响面外 = 零漂移基线；ASan 构建 `build-asan` 打通）；**r13 追记（2026-11-14）：V10 主体落地，批 4 = 7/7 全清**——追加批 **13/14**（仅余 V12，需业主 3GO.nes），总进度 **19/22 ≈ 86%**；门禁 39/39 + 三金标零漂移实测全绿；M1 变异红 90/3 → 还原绿；本日 10 个提交未推送，剩余任务见计划 r13 ⑧）；**r14 追记（2026-11-14）：V8 完成 ⇒「A7 收益上限 ≈ 0，建议永久封口」**（A/B 读数 S1 −0.67% / S2 +1.32%，**方向相反属噪声**；工具侧：生成器 `--variant {base,a7}` + `src/ops_table_a7.inc` + `src/ops_table_variant.h`，**`src/x6502.cpp` 只改 1 行且行数中性**），总进度 **20/22 ≈ 91%**（余 V5 PGO 与 V12 均**等业主 ROM**）；V10 的 **M2/M3 备选变异体闭合**（M2 ⇒ 8K 组红、M3 ⇒ 1K 组红，红点与预登记预期逐字一致）；**🔴 门禁空洞**：kgmqa-123 从未走过 Lua「恢复」路径 ⇒ **V1 的出口判据空洞成立**（脚本只要不崩退出码就是 0），而 `string.dump` 证明 **V1 的纯 Lua 包装确实在二进制里** ⇒ 崩溃（计划外 B）位于门禁从未覆盖的路径上，**根因未钉死**；**已修构建缺陷**：`fceux11_input_famicom_mic_test` 的 LTCG 链接崩溃（见下方坑 13）；门禁 39/39 + Rust 七条全绿；本日 12 个提交未推送）；**r15 追记（2026-11-14）：kgmqa-123 的门禁空洞已闭，并更正 r14 的一处结论**——实测钉死盲区机制：**kgmqa-123 跑脚本时不带 ROM ⇒ runner 的模拟步首轮失败 ⇒ 旧代码静默 `break` ⇒ `fceux11_lua_frame_boundary()` 一次都没被调用 ⇒ 脚本停在第一次 yield ⇒ 只看退出码 ⇒ 判 PASS**；**V1 的纯 Lua 包装修复其实有效**（带 ROM 后同一脚本自证走完 A→B→C→D）⇒ **计划外 B 是 GUI 路径特有**（线程拓扑 + Qt 帧路径），不在 Lua yield 机制。已修：runner 对「模拟失败 / 脚本没跑完 / Lua 报错」一律判失败；kgmqa-123 补 `--rom`（kgmqa-046 同款）；`scripts/phase2_build_tests_json.py` 补齐 **121/122/123**（此前只存在于产物里 ⇒ 重跑生成器会静默丢掉）并把编号检查改为集合式、kgmqa-046 的 `--rom` 对齐 ⇒ **用例清单 123 条与产物完全一致**；⚠️ 新登记 **⑭ 生成器↔产物仍有 133 个字段对漂移**（含 10 条 `failure_means` ⇒ 影响 grade）——**独立工作项，待业主裁决**，见下方坑 15；三条判定腿实测：带 ROM 绿 / 不带 ROM 红 / Lua 报错 红；`cargo test -p f11qa --lib` **181/0**）；**r16（2026-11-15）：发版收口**——版本 v2.0.4（`FCEU_VERSION_PATCH` 4，NUMERIC 公式值 **20004**；FCSX/FM2 版本字段信息性 ⇒ 旧存档/录像可读；§8.3 行 11 的「数值不动 20202」过时口径已更正为整版递增）、CHANGELOG `[2.0.4]` 正式段 + Known limitations、本计划移入 `docs/history/plans/`（内容冻结）；终门禁实测：构建 EXIT=0 + exe 二进制含 v2.0.4 + ctest 41/41 + Rust 八条全绿（含 f11qa 181/0）+ 两态 check；merge `main`/tag/zip/push 待业主 |
| `docs/history/plans/FCEUX11-v2.0.4_追加.md` | **已归档（2026-11-13，r7）**：v2.0.4 的**静态分析技术方向稿**（上游 2.7.0 + master 对标的 12 项候选）。已逐条核验并并入 v2.0.4 构建计划（V9–V25）；**内容冻结，且其中的坐标/事实已被核验修正**（15 处偏差登记在主计划 §二）⇒ **别照原稿做** |
| `docs/history/plans/FCEUX11-v2.0.5_构建计划.md` | **已收口归档（2026-11-18，随 v2.0.5 收口；内容冻结）**：v2.0.5 的构建计划——**上游 mapper 能力对齐** + **长尾纳入**。⚠️ 上游快照 `C:\Users\ikrx2\Desktop\新建文件夹 (2)\fceux-master` 实为 **master 2.8.0**（**不是 2.7.0**）。**核心结论**：① 覆盖面本仓不落后上游（270 号 vs 273 号，差集只有上游新增的 413/451/471）；② 上游只在 6 处更强（矫正活表缺 22 条 / mapper 210 Namco 175·340 / mapper 4 的 NES 2.0 PRG-RAM / mapper 45·134 重写 / MMC5·bandai·mapper 72·19 四项小修 / 3 个新板子）；③ ⚠️ **本仓有两批「静默失效」缺陷——75 个 mapper 号缺 `MapperEntry` 注册 ⇒ 板级 Power 一次都不跑（已运行时实证；r2 从 42 更正为 75），18 个 MMC3 家族变体 `on_power` 被基类顶掉**（r9 从 17 更正为 18：原名单**漏了 mapper 165**，它也设了 `info->Power = M165Power` 且已注册；上游在这些号上是正常的 ⇒ 这才是"上游比我们强"的真实所在）。长尾按业主口径（性价比∈{中,高} ∧ 难度∈{中,低}）纳入 7 条（LT-03/04/08/09/10/16/17），排除 10 条；3 个裁决项（D1 LT-01 第一步 / D2 PGO 默认 ON / D3 mapper 92 模型）。§七 登记了 **LT-03 的一处归因更正**（mapper 252 蓝屏的更早解释是"本仓未接线"）。**进度（2026-11-17）**：**A1（75 号注册接线，r2）/ A2 + A4（18 号板级 Power 接线 + mapper 45 写窗口收窄，r9）/ A3（矫正活表补 22 条 + 修 2 条，r10）/ 线 C（C1–C3 加载卡顿与中文名路径，r5/r7）已落地**；**线 B 四条并行落地（r11）**：LT-08 DMC 已界定 + 落锁（判定句「一次取样 = 4 CPU 周期」）、LT-09 人工验收部分闭合（**V15 实测不通过 ⇒ 录制的 .fm2 全 0，另立 §9.23 缺陷**）、LT-10 GBA 三卡流程就绪（待业主出卡）、LT-16 `start_delay=2` **记为待裁决**（GBATEK 零覆盖 + 四套参照实现均无延迟）⇒ 门禁 `ctest -LE perf` **41/41**；A5/A6/A7/A8 未动。**§9.23（V15 · 录制的 .fm2 movie 全 0）已修（r12，2026-11-18）**：`movie_fm2.cpp` 读回前补 `fseek(mem,0,0)` 一行（治愈 dump 汇聚的全部 4 个调用方；Rust 侧零改动）+ 新回归锁 `movie_roundtrip_test`（**ctest 41 → 42 项**；变异体 8 条可红）；⚠️ 两处口径按代码事实更正：本仓 FM2 为纯文本格式无 `FCEUXM` 魔数（r11 验收措辞有误）、`RedumpWholeMovieFile()` 澄清为非缺陷；🔴 新观察项：**回放帧与录制帧的逐帧等价性当前不成立**（四种 setup 序列四种帧 1 哈希、各自可复现 ⇒ savestate dump/还原帧精确等价性缺口，引擎级既有属性，另立 RE 才动）。**线 A 收尾 8/8（r13，2026-11-18）**：A5（mapper 4 NES 2.0 PRG-RAM）/ A6（mapper 210 三态判型 + wiki 表——实施期证据升级：现行 wiki = 上游表，计划「无权威出处」前提失效；Mesen 2/3 互换与 Dream Master 归类登记观察）/ A7 的 MMC5（默认值 0xFF→0，**金标零漂移**）· bandai x24c02（地址校验）· mapper 72（窗口 $8000）/ A8-471（Impact Soft IM1 移植，S1 强制双路径）全落地，mapper 19 setchr1r 红线只登记；**8 条变异体全红还原**；新锁 `mapper210_mirror_test` + `mmc5_power_defaults_test` ⇒ 门禁 **44/44**；⚠️ `f11qa_direct_smoke` 实测空洞（runner 只跑 `input.rom` 非空项，tests.json 123 项全子进程式 ⇒ 0 项执行退出 0）——独立观察项待立项。⚠️ **板级 Reset 仍被 forwarder 顶掉**（同族缺陷，只登记不修 ⇒ 见计划 §9.22）。**r14 追记（2026-11-18，CI 红 ⇒ 处置 ⇒ 业主裁决方案 A）**：① **A5 回退**——r13 的 mapper 4 NES 2.0 PRG-RAM 分支（上游 2.8.0 逐字照搬）**打挂一类真 ROM**：byte10=0 ⇒ ws=0 ⇒ 完全不分配 WRAM ⇒ `$6000-$7FFF` 通道消失 ⇒ tepples `mmc3bigchrram` 由 PASS 变 FAIL（F11QA `kgmqa-075` ⇒ R4 `pass_to_fail`，grade D）；**本仓 6 个 mapper 4 + NES 2.0 fixture 的 byte10 全是 0**（同受影响）；上游无任何 mapper 4 的 8KB 兜底（`wram_size` 全仓仅一处赋值）⇒ **上游 2.8.0 同款会 FAIL**；NESdev《MMC3》"PRG RAM: Up to 8 KB" ⇒ 声明只能表「有 8KB」或「无」；**业主裁决方案 A（回退）** ⇒ mapper 4 的 WRAM 恒 8KB，Low-G-Man 的 CRC32 特判（ws=0）原样保留 ⇒ 不违反 A5 反向守卫；**锁重写为四腿**（NES 2.0 shift=0 ⇒ 8192 **真实情形腿=r13 缺的那条** / iNES 1.0 对照 / shift=4 ⇒ 8192 声明值不得直通 / battery shift=4 ⇒ 8192），**变异验证闭合**（A5 分支加回 ⇒ 腿1/3/4 红、腿2 绿，**退出码 1** 非假红）⇒ 实测 `kgmqa-075` 恢复 `PASS`（`$6000` 由 `0xFC` 变 `0x00`）；根因分析见计划 §9.25，**上游 issue 草稿待业主审阅**（`docs/history/plans/upstream_issue_mapper4_nes2_prgram.md`，**已归档，未发布**）。② **A7 金标漏面已补**——A7（MMC5 默认值 `0xFF`→`0`，与上游逐字一致）本身正确，但 r13 的验收面只查了 ppu_frame_diff + mapper_byte_diff **漏了 savestate 金标** ⇒ `golden_savestate_hashes.json` 的 mmc5 项失效（`d838366a…`→实测 `e0f45177…`）⇒ 连带 F11QA `kgmqa-022`/`kgmqa-028`（**同 binary 同金标的两条别名**）双红；已更新金标 + **变异验证闭合**（改回 `0xFF` ⇒ hash 精确回到 `d838366a…` 且仅此一项 mismatch）。③ **`movie_roundtrip_test` CI 超时已加固**——CI 上跑满 ctest 默认 1500s 被杀且**零输出**（stdout 全缓冲随进程被杀丢失），本地同一二进制 0.30s/13 项全绿、跑 CI 同序前 12 项也全绿 ⇒ 排除测试间干扰，判为 CI 环境差异；已加**16 个 stderr 阶段标记**（stderr 无缓冲，被强杀也留得住）+ **60s 自带 watchdog**（超时打印卡在哪个阶段并退出码 3）⇒ 下次 CI 若仍挂，日志会直接给出卡点，不再拖满 1500s；⚠️ **根因待 CI 自证**，本地未复现。**r14 追记之二（2026-11-18）**：⚠️ **CI 上的 ctest 失败对无 admin 权限者是黑盒**——job 日志下载要 admin（"Must have admin rights to Repository"），run/job 页面不内联日志正文，check-runs 只有一句 "Process completed with exit code 1" ⇒ **已改 `ci.yml`：ctest 输出镜像进 `$GITHUB_STEP_SUMMARY`**（原退出码保留）⇒ job summary 可经**公开的** check-runs API（`output.summary`）读取 ⇒ 无 admin 也能看到红项与测试自身的 stderr 阶段标记；同时 `movie_roundtrip_test` 设 ctest `TIMEOUT 300`（默认 1500s 正是那次拖掉 25 分钟 runner 时间的原因）。⚠️ **watchdog 机制本身已实证无缺陷**：独立探针（主线程阻塞场景）确认 MSVC 下 `std::thread` + `steady_clock` + `_Exit(3)` 正常触发（5s 触发、退出码 3）⇒ CI 上要么是旧 exe、要么卡在 watchdog 启动之前、要么这次 movie 未挂满（两次 Build 耗时差 15.7 分钟 ⇒ runner 性能不同，时间账不可直接比）。⚠️ **⚠️ 踩坑记录：改 GitHub Actions 的多行 PowerShell 时，`"```"` 里的反引号是转义符、`{...} | Out-File` 的 script block 不能管道、且 run 块会被包成 `. '{0}'` ⇒ 单引号会破坏它 ⇒ 三者叠加会让该 step 0.0 分钟就失败（ctest 根本没跑）；改完必须真在本地 pwsh 跑一遍脚本正文（只验 YAML 解析不够），并断言 run 块内无反引号/无单引号** |
| `docs/history/plans/FCEUX11-长尾项盘点与性价比评定-2026-11-15.md` | **已收口归档（2026-11-18；内容冻结）**：v2.0.4 发布后**遗留长尾的盘点 + 评估**（16 条：NES 9 + GBA 7），逐条给出**重要性 / 难度 / 性价比 / 修复方式 / 验收命令 / 反向守卫 / 非目标**，并列出**外部阻塞条件**（3GO.nes / 训练 ROM / GBA 实体卡 / 真机硬件 / 调试器 / GBATEK 材料）与**批次建议**。§四 是**已封口不再重启**的项（V8 A7 本体等）。⚠️ **盘点类文档，不承诺交付日期**；开工时按其 §六 另立计划文档，收口即移 `docs/history/plans/`。坐标以建档时的 `main` 为准，**过期以源码为准** |
| `docs/history/plans/FCEUX11-GBA兼容性方法论与MKSC取证-构建计划-2026-11-21.md` | **已收口归档（2026-11-21，r2；内容冻结）**：GBA 兼容性**方法论裁定**（通用机制主线、不做逐卡 hack；Tier B = 硬件变体建模；Tier C = 数据表+四门槛，最后手段）+ MKSC（美版 AMKE）取证五批次。结果：无头注入进比赛，**DMA0 HDMA（timing=2，control=0xA660）运行期实测通过**（boot→比赛全链，cartprobe 基线 2400 帧 2081 哈希零超限）；OAM 仿射/普通同优先级按 OAM 序号裁决的锁（`fixtures/oam_priority.rs`，G2 集合 14→16 条、守卫扫描 5→6 模块）出生即绿 + 变异闭合（GBADotnet #64 本仓不存在）；flash 全阶段零写入证实「只在存档动作时写」；SELECT 设置屏入口 = 游戏 UI 条件未命中（**非本仓缺陷**，游戏活表 `0x03004F30` 完整看到按键）转观察项；W3 存档触发降级（触发=业主 GUI 人工、观测工具就绪）。研究区 `Research_only/mksc_study/`（gitignored）README 含全部复跑命令、导航排程与 harness 编码配方 |
| `docs/history/plans/FCEUX11-GBA兼容性批次1-测试分析与优化计划-2026-11-21.md` | **已完成本次任务并归档（2026-11-21，r11；内容冻结）**：GBA 兼容性批次 1（119 张 ROM 首批）——阶段 0 批次普查（工具修正 + I/O 矩阵 + 优先序清单）/ 阶段 1 五个案四路取证（**OBJ 窗口越界 panic 实锤并修复**——vendor panic 家族第三例，ATTRIBUTION §3.2.18；0008 两度定谳翻转终判渲染链忠实）/ 阶段 2 完成；**阶段 3 批次扩展转常规流程**（优先序清单引导，结果追加 测试结果.txt，2/104 已测）。登记开放项：0008 在赛道判定链（(i) 证据 + 业主暂缓）/ 0012 重采样质量 / 0004 截断档归因。方法论教训 4 例入档（poke 变量泄漏 / 帧界伪影 / 抽样误读 / 静态变量不存在时的玩法物理归因） |
| `docs/history/plans/FCEUX11-遗留问题盘点与优化计划-2026-11-18.md` | **已收口归档（2026-11-19；内容冻结）**：对 `CHANGELOG.md` [2.0.0]→[2.0.5] 全部未决项的**全量盘点 + 批次计划**（A~E 五类总表 + 逐项代码实读验证），含业主裁决 **C-1~C-7**（§六）。归档当刻：批 1 全清 + 批 2 三清 + 批 3 材料交付；**批 2.1（A-4 / D1 第一步）受阻**（v2.0.5+ exe 两条 Lua 加载路径静默失效，待小 RE）⇒ 该未决项见 CHANGELOG `[Unreleased]` Known limitations。配套：`docs/history/plans/FCEUX11-F11QA期望值变更-评审稿-2026-11-18.md`（**评审未放行**）、`docs/history/plans/FCEUX11-PGO发布策略立项材料-2026-11-19.md`（PGO 默认 OFF 维持） |
| `docs/history/plans/FCEUX11-v2.0.5_音视频异常缓慢-稳定性审计报告-2026-11-19.md` | **已收口归档（2026-11-19，随阶段 3 收口；内容冻结）**：「音视频异常缓慢」的全量审计——静态 8 条候选（A1–A8）+ 13 组实测矩阵 + 否定证清单。**A1 机制钉死 + 触发门槛量化**（探测 >≈455 ms 才可达）；§十一 三处结论更正（A6 复用分支可达 / §5.4 可达 / 覆盖面收窄）；r3 追记 **A5 实测裁决 = 登记不修**（LQ ≈0.15% / HQ ≈1.1% 帧时间，用户不可感）。取证素材（脚本/截图）在 `.zcode/soundprobe/`（gitignored） |
| `docs/history/plans/FCEUX11-v2.0.5_A1音频探测线程修复-构建计划.md` | **已收口归档（2026-11-19，r6；内容冻结）**：审计报告 §9.2 建议的修复线，业主逐阶段开工——**阶段 1** A1+A2（`audio_probe_gate.{h,cpp}`，窗口冻结 13 981 ms → 0 ms 实测消除）、**阶段 2** 停排空自旋（`audio_sink_wait.h`，0.5 fps → 60 fps 实测消除）、**阶段 3** A3（`SDL_AUDIODRIVER` 作用域化 + sticky，`audio_driver_fallback.h`）+ GBA 节流残留（翻转检测移出 GBA 分支，NES 不再被钉 59.7275 fps）+ A5 实测登记 + §5.4 登记不改。诊断开关：`FCEUX11_AUDIO_TRACE` / `FCEUX11_TEST_AUDIO_OPEN_DELAY_MS` / `FCEUX11_TEST_AUDIO_STALL`。门禁 `ctest -LE perf` 47 → 49 |
| `docs/history/plans/FCEUX11-v2.0.8_许可证合规与崩溃韧性-构建计划.md` | **已收口归档（2026-11-22 立项 r1 → 2026-11-24 v2.0.8 收口 r8/r9；批 1 `29560c7`、批 2 `d9effa1`、批 3 `7c23b2a`；2026-11-24 移入本目录）**：第三方调研报告三条主张的承接线——**批 1 许可证头**（341 个 C/C++ 文件实测无 GPL 文本，分 A 项目自建 / B 上游继承 / C 真第三方三桶，C 桶不盖章；盖章脚本保 BOM/CRLF + `check.py` 进 CI；Rust 侧只补 Cargo.toml 元数据，gba-core 保持 MIT）/ **批 2 崩溃韧性**（专项文档见下行；SRAM 周期落盘根治「崩溃丢电池存档」——`FCEU_SaveGameSave` 此前仅 GI_CLOSE 调用；本地 minidump 崩溃转储，业主裁决 D1 不接 Sentry）/ **批 3 观测**（专项文档见下行；日志 sink 升级 + 诊断对话框 + D2 裁决的 Diagnostics 二级菜单）。⚠️ 报告本身有事实偏差，**§一 实测事实底座与 §六 偏差附录为准，别照报告抄**；批 1 成果记录见 COPYRIGHT_AUDIT.md §6。**v2.0.8 已发布（2026-11-24）**：版本口径提升（`version.h` PATCH=8 ⇒ NUMERIC 20008、CHANGELOG `## [2.0.8]` 定稿、readme 徽章 v2.0.8、站点 12 语言页同步）⇒ 发布流水线四 job 全绿 ⇒ **tag `v2.0.8` + GitHub Release**（附件 `fceux11-v2.0.8-windows-amd64.zip`；二进制双渠道 GitHub Releases + SourceForge，源码包在 SourceForge） |
| `docs/history/plans/FCEUX11-v2.0.8-批2-崩溃韧性-构建计划.md` | **已收口归档（2026-11-22 立项 r1 → 2026-11-23 批 2 收口 r15；主计划 r4/r6；2026-11-24 移入本目录）**：批 2 专项细化——**C1** SRAM 周期落盘五步链路（`GI_SAVESRAM=5` 枚举 → iNESGI/UNIFGI case → `FCEU_FlushGameSave` → fceuWrapper.cpp 驱动层 tick（steady_clock + `SDL.SRAMFlushInterval` 默认 30/0=关，emu 线程锁内、暂停不刷、墙钟限频）→ cart.rs `atomic_write_file` tmp+rename 原子写）/ **C2** `crash_handler.{h,cpp}`（SEH filter + CRT 补丁族 → `MiniDumpWriteDump` → `<base>/crashes/` + crash_log.txt + 探针 `FCEUX11_TEST_CRASH=1`，main.cpp 安装，**零外发 D1 口径**）/ **C3** **已证实存在**（`fceu11_gba_flush_battery` gba_load.cpp:241——脏标志+1 秒限频+每帧+关闭强刷 ⇒ **验证项零代码**，P5 复核通过）。**落地读数**：P1 `e0ff625` / P2 `c5b2a8a` / P3 `5994dab` / P4 `cb2cd7c` 全部已推；门禁 **ctest 49→52**、**formats 158→160**；CI 事故（ctest PATH 注入手工名单漏项 ⇒ 缺 DLL ⇒ Windows 弹框 ⇒ runner 永久阻塞）已在 `a8096cc` 修复并定谳（build-windows=success）；**GI 分发器五路全貌**（iNESGI/UNIFGI 有电池面）在其 §一 |
| `docs/history/plans/FCEUX11-v2.0.8-批3-观测能力-构建计划.md` | **已收口归档（2026-11-23 立项 r1 → 2026-11-24 批 3 收口 r10/r11；主计划 r8/r9；2026-11-24 移入本目录）**：批 3 专项细化（观测能力）——**O1** 日志 sink 升级（`log_sink.{h,cpp}` **零 Qt 依赖独立库**：路径迁 `<base>/logs/fceux11_log.txt`、`"w+"`→`"a"` 不截断、**延迟打开+InitConfig 后重定向**、互斥量、轮转 5 MB×3 代、错误级 urgent、`SDL.LogToFile` 开关；**环形缓冲改内存持有**⇒关文件后 log 视图仍可用）/ **O2** 诊断对话框（`diagnostics_report.{h,cpp}` 数据组装 Qt-free + `DiagnosticsDialog.{h,cpp}`；**计数器全部已存在**⇒零新增埋点）/ **O3** Advanced 下新增 **Diagnostics 二级菜单**（D2 裁决；`AdvancedSub`/`advancedSubTitle` 各 +1；**i18n 全流程**：14 源串×12 语言手写 .ts（本机无 lupdate）；三门禁 `check_menu_slots`/`i18n_coverage`/`check_simp_trad` 全绿）。**落地读数**：P1 `7557afa` / P2 `78d329c` / P3 `807f572` / P4 `7c23b2a`+`3cb06dd` 全部已推；门禁 **ctest 52→54**、`log_sink_test` 26 腿 + `diagnostics_report_test` 12 腿（**变异体全闭合**） |
| `docs/history/plans/FCEUX11-v2.0.9_第三方审计V2整改与CI收敛-构建计划.md` | **已收口归档（2026-11-25 立项 r1 → 同日 r4 收口；随 v2.0.9 发布归档，内容冻结）**：第三方二次审计 V2 的整改线——**P1** Rust crate 锁测试进 CI（此前 CI **完全没有 cargo 环节**，约 1197 项锁测试只在本地跑）、**P2** 崩溃报告一次性化（一次崩溃 ⇒ 恰好 1 个 dump + 1 行摘要；转储文件名不再互相覆盖）、**P3**（核实中新发现，报告未提）v2.0.8 静默废掉 `fceux_diag` 背迹（`std::set_terminate` 单槽被顶替；且实测证明 SEH filter 抢在 terminate 之前 ⇒ 单靠串联不够，须走 **pre-report hook**）、**P4** CI 收敛（**删除 `ci.yml`**，独有检查移植进 `f11qa.yml`；ctest 换严格版——旧的带 `continue-on-error` 会吞掉所有失败）。**r4 = 发版前的 F11QA 权威性复核（§八）**：绿 run `45519067047`（HEAD `78737b4`）逐项取证 ⇒ **NES 侧权威性达到发版要求**（ctest 55/55 + Rust 1197/0 + 矩阵 123 项 grade B / `pass_to_fail=0`；10 条失败 = 冻结基线 13 条 − 本轮修好的 3 条），**登记 5 条残留项 G1–G5**（G1 三份期望值文件本身无门禁保护 / G2 `total_min=120` 比 123 松 3 条 / G3 advisory 占 41% / G4 GBA 无外部 oracle / G5 blargg 46 条已知失败）⇒ **均不阻塞发版**。⚠️ **required check 名会从 `CI / build-windows` 变成 `F11QA / f11qa`**；⚠️ 本仓**无分支保护**（业主 2026-11-25 裁决）⇒ 门槛由 `release.yml` 的依赖链承担，**期望值文件的改动只能靠人工复核 diff**。全部结论以**实测**为准，探针脚本在 `Research_only/audit_v2_probe/`（gitignored） |
| `docs/history/plans/FCEUX11-mapper0-Rust全量移植-构建计划-2026-12-06.md` | **已收口归档（2026-12-06 立项 r1 → 2026-12-07 r6 收口）**：**mapper 0（NROM）全量移植 Rust** —— NES 侧 mapper"规范化重构"的第一块。① Rust 侧是**零依赖叶子 crate** `crates/fceux11-mapper`（`plan` / `nrom` / `state` / `ffi`）的**纯状态机**，产出效果计划（`Plan`）；C++ 侧 `src/mapper0_rust.cpp` 是**唯一**的执行器与 C ABI 调用点。② **legacy C++ mapper 0 已删除**（`NromInitLegacy` / `NromPowerLegacy` / `NromCart` / `nrom_cart.h`），并存期的后端开关（`SDL.MapperBackend` / `FCEUX11_MAPPER_BACKEND`）一并移除；`NROM_Init` 符号与 loader 表（`ines_bmap.h` / `unif_bmap.h`）**零改动**。③ **parity 预言机换形态**：从"活着的另一实现"改为**冻结指纹** `tests/fixtures/golden_mapper0_fingerprint.json`（2026-12-06 从 legacy 捕获），`mapper0_golden_test` 逐项比对逐帧缓冲 / WRAM / PRG 窗口 / 16 字节状态体 / 存档哈希，**4 档 `RAMInitOption` × 2 个真实 ROM**。④ 顺带钉住两个此前零覆盖的隐蔽点：**WRAM 初值不是恒 0**（`FCEU_MemoryRand`，取决于 `RAMInitOption` ⇒ Rust 只拥有分配，填充图案留在 C++）、**双载顺序会让 PRNG 状态不对等**（须显式播种）。⑤ 三条变异体（M3 WRAM 尺寸 / M4 登记相位 / M5 去掉 WRAM 填充）实测均能让门禁变红。⚠️ **P4 期间的两处自我更正**：r1 写的「登记挪到 power ⇒ 电池永不写」**不成立**（`Cart::addSaveGameBuf` 双写，R2 由高降中）；r1 的出口判据 `grep NROMPower src/` **字面不可能为空**（`famicombox.cpp` 的 `SSSNROMPower` 属另一块板），已改为"mapper 0 的 legacy 实现符号清零"。 |
| `docs/plans/FCEUX11-mapper全量Rust迁移-构建计划-2026-12-26.md` | **在途 · P0 已完成（r5）· Q1–Q9 已裁决**：mapper 全量 Rust 迁移（141 个已注册 legacy 板文件 / 200 个 Init / 22,562 行）。**P0 交付物** = `docs/plans/FCEUX11-mapper全量Rust迁移-P0-清点与基线冻结-2026-12-26.md` + `…-P0-逐板矩阵.md`；清点脚本 `scripts/mapper_audit/mapper_legacy_audit.py`（两法交叉 + 6 条变异体自检，`--self-test` 可复跑）。⚠️ **P1-3 已完成（r10）：全地址 PPU 事件 + 第二扫描线 hook 槽**（`docs/plans/FCEUX11-mapper全量Rust迁移-P1-3-全地址PPU事件与hook2槽-2026-12-27.md`）—— **Rust 侧零改动**（`is_known_event_kind` 已含 3|4）；C++ `HookHolder` 加 **`hb2` 槽** + `install_hb2`（`GameHBIRQHook2`）+ `release()` 清理；**未掩码双层守卫**（Rust `the_event_entry_passes_a_unmasked` 源扫描 + C++ 无 `0x1FFF` 源扫描）；新门禁 `mapper_event_hook2_test` ⇒ ctest **75**；变异体 4/4 闭合。⚠️ **P1-4 已完成（r11）：op 9/10 实装 + op 22/23 新增 + CheatRam 扩 cell**（`docs/plans/FCEUX11-mapper全量Rust迁移-P1-4-op扩容与CheatRam-2026-12-27.md`）—— **显式推翻 op 9/10「保持拒绝」裁决**；Rust `OpKind` 22 `SetupPrgMapping` / 23 `SetupChrMapping` + 内存源 id（0=WRAM / 1+k=cell / 254=CHR0 / 255=NTARAM）+ 5 个 `PlanOp` 构造器 + `p1_4_op_encodings_are_frozen`；C++ `Env`/`BridgeState` 加 `cells`/`cell_count`（create/`make_env`/release 接线）、`resolve_mem` 统一源解析（未知/越界/不允许=硬错）；op 9 四页字节打包 `a`、op 10 `aux=源,a=offset,b=page|ram<<8`、op 13 `aux=源,a=pages|offset<<8`（旧编码同形）、op 22/23 `aux=chip,a=源,b=size|ram<<31`；新门禁 `mapper_op_p1_4_test` ⇒ ctest **76**；变异体 9/9 闭合。**布局不变、仍 rev 6**。⚠️ **P1-5 已完成（r12，P1 收口）：UNIF 板名表下沉 + MMC3 profile 形式化**（`docs/plans/FCEUX11-mapper全量Rust迁移-P1-5-UNIF板名表与profile形式化-2026-12-27.md`）—— formats `UnifBoardInfo` 加 `board_code`（158 条 = 63 Rust（iNES 号/哨兵 300–335）+ 95 legacy（−1）；`scripts/mapper_audit/gen_unif_board_codes.py --check` 0 漂移）；`unif.cpp` 的 `mapper_no` 优先 Rust 板码（41 名与 registry 恒等、等价锁）；新 `mapper/boards/mmc3/profiles.rs`（74 行 C++ `kProfiles[]` 镜像 + 双向锁：改 C++ 不重编也红）；新门禁 `mapper_unif_table_test` ⇒ ctest **77**；变异体 8/8 闭合。**P1 五步（0..5）全部完成 ⇒ P1 出口满足；仍 rev 6 无新符号。** ⚠️ **P2-0（r14）完成（S1+S2 预勘察，未改产品源码）**（`docs/plans/FCEUX11-mapper全量Rust迁移-P2-0-试点可表达性预勘察-2026-12-27.md`）—— S1：本机 ninja `#deps 0` 根因 = CMake 4.3.1 中文 locale 错解码 `cl /showIncludes` 的 UTF-8 前缀（`CMake{C,CXX}Compiler.cmake` 改回 `注意: 包含文件:  ` + 重配 ⇒ 实测 `#deps 58`）；S2：**90 可表达**（op 1..23 + tick + hook2 + EVENT_PPU_FULL + 18 cells）；**vrc6 音频 GAP-V1（`nesincsize`/`soundtsinc` 未暴露）与 GAP-V2（mid-frame 写即刷新）**；**mmc5 不可表达**（cells 38>24 · `mmc5_bg/spr_vpage` 无 op · `FFCEUX_PPURead/Write`+`MMC5_hb`+`MMC5Hack*` 反向耦合）⇒ **D1/D2/D3 已裁决（r15）并由 P2 试点落地（r16）**：**P2 完成**（`docs/plans/FCEUX11-mapper全量Rust迁移-P2-试点收口-2026-12-27.md`）—— mapper 90（含 UNIF TEK90）与 vrc6(mapper 24) 已迁 Rust（handler id **102..111** m90 / **112** vrc6；`dispatch.rs` 六族；**ABI rev 7** 加性 `fceux11_mapper_audio_set_clock`；adapter HQ 域修正 `hi_fill=SOUNDTS` + 写后 flush；`Mapper209/211`/`Mapper26` 留 legacy）；90 冻结指纹 `golden_mapper90_fingerprint.txt`（legacy 先捕获）；tick 微基测 **8.0–8.6 ns/call**（≈0.51% 帧）；mmc5 按 Q1 登记不迁（CHANGELOG + §八 9）；合并后主树：构建 EXIT=0 · ctest **80/80** · mapper **239/0** · formats **171/0** · f11qa **185+15/0** · license **684/58** · 变异体 17/17。CI #249 红已由 `0a088aa` 修（旧 D2 断言），#250 绿。 ⚠️ **P3 第 1 批已完成（2026-12-29）**：F01 / F05 / F15 / F47 / F48 五族（21 板文件 / 23 iNES 面 / +3 UNIF 名）迁 Rust（前置加性 op 24/25；handler id 113..146；`dispatch.rs` 11 族）；先 legacy 捕获的族级指纹全部逐字通过；主树构建 EXIT=0 · ctest **86/86** · mapper **316/0** · formats 171/0 · f11qa 185/0 · license 694/58 · UNIF 158/67/0 · 审计基线 rebase（self-test 6/6）· 变异体 73/73。交付件：`docs/plans/FCEUX11-mapper全量Rust迁移-P3-第一批收口-2026-12-29.md`。 ⚠️ **P3 第 2 批前置已完成（2026-12-29，r18）**：审计锚盘点改为读取 `runner/mapper_cases/*.rs`（无锚 69→65）；加性 op **26 SetChr2r** + `mapper_op_chr2r_test`（变异 2/2）；协议 r4/族表 CSV 刷新为 61 族；第 2 批 = 18 族 / 55 文件 / 42 真实无锚，锚先行 4 worker，handler 147..231 预留，30 个 sentinel 预留 600..629（不提前写 `unif.rs`）；主树 ctest **87/87** · mapper **317/0** · 审计 self-test 6/6。基线件：`docs/plans/FCEUX11-mapper全量Rust迁移-P3-第2批执行基线-2026-12-29.md`。 ⚠️ **P3-2A 锚先行已完成（2026-12-29，r19）**：4 个 detached worker / 18 族 / 55 文件 / 42 真实无锚，1758 golden 步、1806 断言、14/14 变异；4 个组级锚门禁合入，主树 ctest **91/91**；未迁板、未改产品源码/handler/op/sentinel。收口件：`docs/plans/FCEUX11-mapper全量Rust迁移-P3-第2批锚先行收口-2026-12-29.md`。 ⚠️ **P3-2B pilot 已完成（2026-12-29，r20）**：origF40/F41（222/471）迁 Rust，handler 225/226，golden 原样通过，变异 11/11；主树 ctest **92/92** · mapper **340/0** · 审计 self-test 6/6；生成器刷新为 59 族 / 低 16，剩余 16 族迁移基线见 `docs/plans/FCEUX11-mapper全量Rust迁移-P3-第2批迁移基线-2026-12-29.md`。 ⚠️ **P3-3A 锚先行（2026-12-30，r22）+ P3-3B 迁移（2027-01-01，r23）已完成**：12 个中风险族（`origH01`..`origH12`）/ 21 个 legacy 板文件 / 38 个板面全部迁 Rust（worker 提交 `4cb7f5f` / `e118561` / `1f76d51` / `e268193`，合并 `41176b3` / `0871dff` / `1a6be95` / `15751c0`，集成者另落 `7707db3` / `9a4bea0`）；主树终门禁（Release）构建 EXIT=0 · `ctest -LE perf` **105/105** · mapper **706/0** · formats 171/0 · f11qa 185/0 · license 714/58 · UNIF 158/125/0 · 审计 self-test **6/6**；变异 **63/63**。计数：iNES **184/51** · UNIF **125/33** · Init **253/88** · 注册 legacy Init **75** · legacy 文件 **44** · 行数 **12646** · 族 43→**31**（中风险清零，剩中高 6 / 高 25）· 无锚 23→**17**。⚠️ 三条集成期硬约束：**handler id 用桥内 `constexpr`**（不动 `plan.rs` / `build.rs` / `mapper_rust_exec.cpp`）、**`lib.rs` 桥名单必须字典序**（`only_the_bridge_files_call_the_mapper_c_abi` 比的是排序集合）、**handler 表必须叫 `kReads[]`/`kWrites[]`**（否则逃过 D1 守卫）；sentinel 新区间 **630..659**（本批 630..634，635..659 预留）。收口件：`docs/plans/FCEUX11-mapper全量Rust迁移-P3-第3批迁移收口-2027-01-01.md`。
| `docs/plans/FCEUX11-安全扫描报告核实与修复计划-2027-01-01.md` | **在途 · P0 与 P0-b 已完成（r1/r2，2027-01-02）**：第三方安全扫描报告（`docs/third_party_report/SecurityReview_2027年1月1日/`，审计基线 = `2e24cb1`）的**逐条核实 + 修复计划**：42 条报告发现 + 17 条新发现**全部核实完毕**（5 条只读取证线 + 集成者一手复核，所有「更严重 / 不成立」结论均二次核对）。**3 条 High 全部成立**（IPS 零长度 RLE → 65,536 字节堆越界写 / AVI 嵌套 LIST → 栈溢出 / `getFileBaseName` 无界写）；**报告 7 处需更正**（S-42 被否证、S-05 降级不采信、S-14 论证不严谨、S-29 路径漂移、S-08 入口实为 CLI、S-10 持久性被高估、D-03 计数过时）；**S-29 / S-30 抬为 Medium**。⚠️ **P0 八条已收口**（`docs/plans/FCEUX11-安全修复P0-收口-2027-01-02.md`）：S-01/S-02/S-03/S-04/S-05/S-13 + N-01/N-02 ⇒ 新增 4 个**可判别**回归测试（`security_p0_{a,b,c,d}_test`）；主树 ctest **109/109** · mapper 706/0 · formats 171/0 · f11qa 185/0 · license 714/58 · UNIF 158/125/0 · 审计 6/6；变异 **5/6 判红**（D-M2 存活如实登记）；过程中更正两处**测试缺陷**（A7b 越界期望向量、D 测试零信息量 → 补确定性腿）。⚠️ **P0-b 两条已收口**（`docs/plans/FCEUX11-安全修复P0b-收口-2027-01-02.md`）：**S-14/N-05**（LQ 音频：Rust 切片由 v 域改元素域 `ceil(end/16)` + 引擎容量硬上限 + v 域 end 显式传给板子 ⇒ 音频金标 **0 采样容差**、逐字节未漂移；C++ 传参与 ABI 一字未动）**+ S-31**（执行器解析内存区域改为**指针 + 长度** ⇒ op 10/13/22/23 越界硬错，其中 size 可达 2 GiB）；主树 ctest **110/110** · mapper 708/0；变异 **4/4 判红**；`Env`/`MapperCell`/op 编码/ABI rev 全部未动。**下一批 = 安全 P1**（S-06/S-23/S-24/S-07/S-08/S-29/S-30/S-10/S-11/S-12/S-15/S-16/S-17/S-22/S-25）**或** mapper 迁移（中高 6 族 → 高 25 族）——**冻结规则已解除**。⚠️ **R1（需业主裁决）**：`Env` 是 rev 6/7 冻结面、不带 WRAM 长度 ⇒ 未把 WRAM 注册成 cell 的板子只能用 32 KiB 上界（8–32 KiB 之间的越界放行），彻底闭合需给 `Env` 加 `wram_len`（动冻结面）；**R2** coolboy 档 >32 KiB WRAM 会被误拒（fail-closed）。 |
⚠️ **P1-2 已完成（r9）：扩展音频 6 入口接线**（`docs/plans/FCEUX11-mapper全量Rust迁移-P1-2-音频入口接线-2026-12-27.md`）—— trait 6 个 audio 方法（默认空）+ ffi 6 入口真实现（null ctx / null out+count>0 → 硬错；count==0 空操作）+ 共享桥薄 adapter `RustExpansionAudio`（`engine_audio_end() = (SOUNDTS<<16)/soundtsinc`）；**`count` 语义定死**：legacy `fill(count)` 的 count 是 `end&0xF` 残余（非样本数）、HQ 无参 ⇒ adapter 统一传 `end`（LQ 写 `out[v>>4]`、HQ 写 `out[v]`）；**G14 源扫描** `audio_impls_stay_one_way_and_pure`；调用点白名单二次演进：**7 个 rev6 入口各恰好 1 处**（全在 `mapper_rust_bridge.cpp`）；新门禁 `mapper_audio_entry_test` ⇒ ctest **74**；变异体 4/4 闭合。
⚠️ **P1-1 已完成（r8）：CPU tick 入口接线**（`docs/plans/FCEUX11-mapper全量Rust迁移-P1-1-tick入口接线-2026-12-27.md`）—— `fceux11_mapper_tick` 从「-1 哨兵」变真入口：trait `MapperBoard::tick`（默认 false）→ 共享桥 `mapper_bridge::tick` / `apply_tick_result`（`X6502_IRQBegin(FCEU_IQEXT)`）；**G13 双层守卫**（签名层 + 源扫描 `tick_impls_stay_pure`）；**调用点守卫改为白名单**（tick 仅桥 1 处 / 6 个音频仍 0 处）；新门禁 `mapper_tick_entry_test` ⇒ ctest **73**；**性能基线** `fceux11_bench_mapper_tick`：裸 **2.58 ns/call** / 桥 **4.99 ns/call**（P2 尺子 ≈ **33 ns/call**）；变异体 4/4 闭合。
⚠️ **P3 并行协议已定稿（r7）**：`docs/plans/FCEUX11-mapper全量Rust迁移-P3-族划分与并行执行协议-2026-12-27.md` —— 141 个 legacy 板文件切出 **66 族**（最大 8 板/族，生成器 `scripts/mapper_audit/mapper_legacy_audit.py --families` 产出，勿手搓），**P1 五步必须串行（共享文件密集）· P3 可并行 4–8（族为单位）**；⚠️ **op kind 与 handler id 是全局稀缺资源，必须由集成者集中分配**（撞号 = 静默错配）；并行前提 = 每 agent 一个 `git worktree` + 独立 build dir + `CARGO_TARGET_DIR`（生成头落在源树且 gitignored ⇒ 不隔离必抢写）。
⚠️ **P1-0 已完成（r6）：ABI rev 5 → 6 定档**（Q3 的「单独提交、单独评审」件 = `docs/plans/FCEUX11-mapper全量Rust迁移-P1-0-ABI定档-2026-12-26.md`）—— 新增 **7 个 rev 6 入口**（`tick` + 6 个扩展音频，**未接线时返回硬错哨兵 -1**）+ **2 个事件 kind**（`EVENT_PPU_FULL`=3 / `EVENT_SCANLINE2`=4）；**`aux` 不扩宽、cells/plan 不扩容** ⇒ 四族布局零变化；⚠️ **两个坑**：① 合并头里的 mapper `#define` 块是 **`src/rust/build.rs` 手写的**（cbindgen 不覆盖）⇒ 只改 Rust 常量不会改生成头；② **生成头不被 ninja 跟踪** ⇒ C++ 的 `static_assert` 只在 TU 重编时求值 ⇒ rev 6 的原型另有 **Rust 侧文本锁**（`the_rev6_prototypes_reach_the_generated_header`）。⚠️ **r5 已在主计划 §1.2 / §1.3 / §1.5 就地标注三处事实底座更正**（`public Cart` 子类 0 → **78/141 已用新式 `MapperEntry` + Cart 工厂**；EEPROM 24C0x 2 → **1**（仅 `bandai`）；`GameHBIRQHook` 14 须写清「只认安装点」口径）**与一处闭合**（CPU 钩子调用链 **35/35 纯净**）⇒ **读主计划时以 r5 标注为准**。档位定案：文件级 **A 76 · B 21 · C 44**；容量需求：**`aux` 不扩宽**、cells/plan **不扩容**；锚缺口：**141 个 legacy 板里 64 个无锚**、UNIF 零 `.unf` ⇒ Q4「无锚板不得迁」是 P3 主前置 |
|| `src/rust/crates/gba-core/ATTRIBUTION.md` | 上游出处、本地补丁集**逐处**说明、重新 vendor 流程 |
| `docs/history/plans/FCEUX11-datalatch族-Rust全量移植-构建计划-2026-12-08.md` | **已收口归档（2026-12-08 立项 r1 → 2026-12-12 r15 收口；内容冻结）**：**datalatch 一族（mapper 2 UNROM / 3 CNROM / 7 ANROM / 13 CPROM）全量移植 Rust** —— mapper 规范化重构的第二块（第一块是 mapper 0）。① Rust 侧 `crates/fceux11-mapper` 新增 `latch/`（**共享核心 `mod.rs` + 四个独立板模块** `uxrom.rs`/`cnrom.rs`/`axrom.rs`/`cprom.rs` —— 方案 C：**共享代码、不共享状态**）+ `ffi_latch.rs`（8 个 C ABI 符号）；C++ 侧 `src/mapper_latch_rust.cpp` 是**唯一**调用点与计划执行器。② **legacy 已删除**（四个 `*Sync` + 四个 Cart 子类 + 临时后端开关 `FCEUX11_MAPPER_BACKEND`）；四个 `*_Init` 保留为 trampoline ⇒ loader 表**零改动**；`Latch_Init`/`LatchPower`/`LatchWrite`/共享静态量**保留**（其余 26 块共用 `Latch_Init` 的板一字未动）。③ **parity 锚** = 冻结指纹 `tests/fixtures/golden_mapper_latch_fingerprint.json`（**40 用例 / 615 断言**，2026-12-08 从 legacy 捕获），`mapper_latch_golden_test` 是 ctest 项（**每次 push 都跑**）。④ **M1–M7 七条变异体**在删除 legacy 后复核仍全部变红、读数与删除前**逐字一致**。⑤ **登记不改的项**：**R20**（legacy 死代码被复刻：UNROM 状态体 mirror 字节恒 `0x00`）· **R16/R21–R23**（UNIF 路径无锚 + 三条 loader 缺陷）· **§8.7 D1–D4**（与 NESdev 的四处偏差，parity-first 一律不改）· **§8.8**（`$6000` 写窗口 op 无覆盖）· **§8.9**（Rust latch 的 init 失败不会让装载失败，业主裁决不接线）。⚠️ **两处判据口径**：**G2 的字面 grep 不可能为空**（`.h` 文档注释 + 两个生成头）⇒ 判据应读作"只有一个 .cpp 调用它" · **G8 需改写 4 处 mapper 0 时期的历史注释**（纯注释）。**版本号未动；未 push / 未 tag。** |
| `docs/history/plans/FCEUX11-UNIF装载器专项-构建计划-2026-12-12.md` | **已收口归档（2026-12-12 立项 r1 → 同日 r3 收口；内容冻结）**：mapper 框架化计划的 **P3-0 前置 B**（该计划 §七 R10 明文要求「前置 B 属行为变更 ⇒ 须另立计划文档 + 发版评审」）。① **R21** —— 标准 `PRG0`/`CHR0` chunk 曾被**静默丢弃**（下标按二进制比 `idx < 32`，ASCII `'0'`=48 落空；不报错、MD5 也不计入、解析器仍返回成功）⇒ 改为 legacy 口径 `ID[3]-'0'`、域 **0..15**、**越界硬失败**；C++ 加魔数预检，把解析失败还原成 legacy 的 `Error reading UNIF ROM image.` + `LOADER_HANDLED_ERROR`（此前会被映射成 `INVALID_FORMAT` ⇒ 装载器链继续试 FDS/GBA）。② **R22** —— UNIF 曾**恒建 mapper-0 cart** 并把板级 `Power/Reset/Close` 换成 forwarder ⇒ 改为按**真实板**建 cart：经两边逐字相同的 **Init 函数指针**在注册表里解析（新增 `fceu11::find_mapper_by_init`，**零手写映射表、不会漂移**）；注册表没有的板**不建 cart**、保留板级指针（**不回落 mapper 0**，否则 R22 原样复发）。③ **两条必修项**：**N1** `sboardname` 悬空（UB：非首次装载且无 MAPR 时 `strcmp` 读已释放内存）· **N2** CHR-RAM 曾无条件落在 chip 0、R21 修好后会覆盖 `CHR0`。④ **新门禁**：仓内**第一个 `.unf` 夹具** + `unif_load_test`（ctest 60 → **61**，14 条）+ `fceux11_rust_unif_load` 的 8 条解析器单测（formats 160 → **168**）。⑤ **变异体**：U1/U2/U3 闭合（U2 ⇒ 10/4，并暴露「修复前是**静默用陈旧 mapper-0 上下文上电**，比报错更糟」）；**U4（N1 还原）⇒ 14/0 不红（读已释放内存是 UB）⇒ 如实登记 N1 无确定性锚**。⑥ **N3–N10 登记不改**（含「iNES 全局量在 UNIF 路径缺失」，波及 8+ 板文件，另立小项）。⚠️ ~~业主裁决 D5 = 先只入库、暂不发~~ ⇒ 该行为变更**随 v2.1.2（2026-12-13）发布**，见 `CHANGELOG.md` `[2.1.2]`。**收口时版本号未动；未 push / 未 tag。** |
| `docs/history/plans/FCEUX11-mapper-Rust移植框架化-构建计划-2026-12-12.md` | **已收口归档（2026-12-12 立项 r1 → 2026-12-13 r14 收口；内容冻结）**：**mapper Rust 迁移的框架化 + datalatch 族整族清零** —— 规范化重构的第三块（第一块 mapper 0、第二块 latch 四板）。① **P1 框架收敛**（5 提交）：单一计划执行器 `src/mapper_rust_exec.{h,cpp}` · 统一 C ABI `fceux11_mapper_*`（`ffi_latch.rs` 删除）· op/handler 常量进生成头 · board profile 扩展 · `golden_common.h` 公共夹具。② **P2 失败语义与覆盖洞**（2 提交）：失败标志全局唯一 + R23 连锁毒化修复（清零放**两个 loader 入口**，不是板级 init）+ `FCEUX11_TEST_MAPPER_INIT_FAIL` 可触发探针 + W1（`$6000` 写窗口）用例。③ **P3-0 前置**：A = 扩第 14 个 op kind `SetChr8r`（r7）· B = UNIF 装载器专项（r8，另立并归档）。④ **P3 整族清零**（r9–r13，7 提交）：26 板收敛为一张 profile 表（`boards/latch/profiles.rs`）→ 全部走 Rust → **legacy 机制清零**（`Latch_Init` / `LatchPower` / `LatchWrite` / `LatchClose` / `StateRestore` + 十个文件级静态量删除，`datalatch.cpp` 806 → **505** 行，30 个 `LatchRustInit` 蹦床 / 30 条注册）· **A1 名单 75 → 62** · C 类两板经 `UnifMapperEntryRegister` 入 Rust（**独立列表** ⇒ `find_mapper(300/301)` 仍返回 null；`find_mapper_by_init` 扫两个列表）。⑤ **两处非字节可见语义变化**：Close 不再释放 WRAM（改为下次 init 时释放）；13 个号首次拥有 17 字节 mapper 状态体（不进存档）。⑥ **证据双轨（本轮最重要的方法论产出）**：**指纹只证明"没变"，不证明"迁对了"** —— 发现并实证它的 PRG 维度是**盲的**（24 个 P3 用例的 `dup_program` 把同一段程序复制进每个 16 KiB bank 再统一填 `0xEA` ⇒ 四个 bank 逐字节相同；把 86 号 `latch_init` 0xFF→0x00 后 **615 条断言仍全绿**）⇒ ① 修夹具（每 bank 独立填充，程序以 `BEQ *-0` 自旋、填充区永不执行）② **自基线重捕获**（只有 `prg_power`/`prg_window`/`roundtrip` 变动、只涉 24 个 P3 用例，16 个 pre-P3 用例逐字段零差异；指纹文件头分写两段溯源：`U1..W1` 仍是 legacy 锚，`M11..B241` 是 Rust 自基线）③ **op 级独立锚** `the_p3_boards_map_exactly_as_the_legacy_sync_bodies_do`（26 板 × power/一次 0xA5 写，**手抄自** `0908283:src/boards/datalatch.cpp` 的 `*Sync`，另加 78 `submapper` / 97 镜像开关 / 241 `latche|8` / 300 bit6 四条真分支；写表当场抓出三处手算错误，每次实现都对）。⑦ **六条能力变异体**全闭合：写窗口 611/4 · 初值 614/1 · wram 612/3 · 写处理器 454/161 · 状态体 612/3 · 存档标签 575/40，还原后 **615/0**。⑧ **P4**：§十一 判据表（含新增**证据闸门**：每个新家族必须有与实现无关的独立锚，只有自捕获指纹 = 不合格）· `CHANGELOG.md` `[2.1.2]` · 本治理表 · mapper crate 门禁基线 **117 → 104**（P3 ① 删掉四个 per-board 模块连同其单测）。**终态门禁**：`ctest -LE perf` **61/61** · latch 指纹 **40 用例 / 615 断言** · mapper0 64/0 · `mapper_load_test` 10/10 · `unif_load_test` 26/0 · `mapper_byte_diff` **175 案 169 pass / 6 skip / 0 fail** · mapper crate **104/0**。**计划收口时版本号未动；随后随 v2.1.2（2026-12-13）发版。** |
| `docs/history/plans/FCEUX11-addrlatch族-Rust全量移植-构建计划-2026-12-14.md` | **已收口归档（2026-12-14 立项 r1 → 2026-12-17 r15 收口；内容冻结）**：**addrlatch 一族（23 板）Rust 全量移植 + mapper 框架五项扩展** —— 规范化重构的第四块（mapper 0 → datalatch 4 板 → datalatch 26 板 + 框架化 → addrlatch 23 板）。① **项目落点**：19 个 iNES 号（A 类 58 / 59 / 60 / 61 / 92；B 类 14 个此前未注册号 174 / 200 / 201 / 202 / 204 / 212 / 213 / 214 / 217 / 227 / 229 / 231 / 242 / 261）+ 4 张 UNIF 专用板（190in1 / 43272 / G-146 / NTD-03，sentinel **302–305** 经 `UnifMapperEntryRegister`，`find_mapper(302..305)` 仍 null）；**A1 未注册名单 62 → 48**。`src/boards/addrlatch.cpp` 从 565 行缩为 198 行 = 23 个 `AddrLatchRustInit` 蹦床 + 23 条注册（legacy 共享机制在 P3 被 `/W4 /WX` 强制提前删除，r13 订正 P4 范围只剩守卫 + 变异体）。② **框架扩展（P1，ABI 修订 3 → 4）**：`MapperInit` 40 → 48 B（`latche_len` + `dipswitch_ptr`）；新 FFI `fceux11_mapper_reset`；handler id 16–21（`CartBROB` + 4 个读处理器 + addrlatch 写）；共享 `dipswitch`（`DIPSW` 存档块）；新 op kind **15** `SetChrMappingWritable`（mapper 227 CHR-RAM 写保护）。③ **证据链**：A 类 5 板既有 16 B 金标逐字节不变（`mapper_addrlatch_golden_test` 40/0）；B/C 18 板以删 legacy 前捕获的行为指纹为锚（`golden_addrlatch_fingerprint.txt` 18 板 × 9 步，`mapper_addrlatch_fingerprint_test` 217/0，r13 订正「无 B/C 状态体金标 / 无逐板 op 表 / 无新 ROM 夹具」）；`mapper_byte_diff` 175 案零漂移。④ **语义变化（非字节可见）**：Close 不再立即释放 WRAM（下次 init 释放，Q6）；14 个 B 类号首次注册并获 16 B 状态体；UNIF 43272 诊断 `printf` 不再输出（Q4）；legacy 怪癖照抄——`UNL43272Read` 的 `CartBR(A & 0xFE)` 字面量清高字节（P4 补测钉住）。⑤ **P4 守卫/变异体**：Rust G7 `the_legacy_addrlatch_mechanism_is_gone` + G10 扩 23 sync/5 Cart；G8 加 mapper 58 注入；{unif,golden,fingerprint} 测试补读处理器行为；**L1–L10 变异体全红还原**（130/1·130/1·130/1·130/1·130/1·127/4·130/1·130/1·129/2·130/1 → 131/0）。⑥ **P5 收口（r15，2026-12-17）**：CHANGELOG `[2.1.3]`（含 Known limitations）· 版本 **v2.1.3**（PATCH 2→3，NUMERIC **20103**，`version.h`/`CMakeLists`/readme/站点 12 语言页同步）· 本计划移入 `docs/history/plans/`。**终态门禁**：`ctest -LE perf` **67/67**（61 + 6 项）· mapper crate **131/0** · `mapper_load_test` 10/10（名单 48）· `unif_load_test` **54/0** · `mapper_byte_diff` 175 案 169/6/0 · 许可证头 EXIT=0。**未 tag / 未 push。** |
| `docs/history/plans/FCEUX11-mmc3族-Rust迁移与框架扩容-构建计划-2026-12-17.md` | **已收口归档（2026-12-17 立项 r1 → 2026-12-21 r9 收口；内容冻结）**：**MMC3 家族 41 个 Init Rust 全量迁移 + mapper 框架 ABI rev 4 → 5 扩容** —— 规范化重构的第五块（mapper 0 → datalatch 4 板 → datalatch 26 板 + 框架化 → addrlatch 23 板 → MMC3 41 Init）。① **家族落点**：42 板码 = 31 个 iNES 号/入口（4 / 12 / 37 / 44 / 45 / 47 / 49 / 52 / 74 / 76 / 114 / 115 / 118 / 119 / 134 / 165 / 191 / 192 / 194 / 195 / 196 / 197 / 198 / 205 / 245 / 249 / 250 / 254 / 361 / 366 / 406）+ 11 个 UNIF-only sentinel 306–316（UNLMaliSB / TBROM / TEROM / TFROM / TGROM / TKROM / TLROM / TSROM / TLSROM / TQROM / HKROM）；196 / 197 / 361 / 366 首次注册（A1 名单 48 → 47 → 43）；`mmc3.cpp` 1655 → **449 行**（只剩 legacy 内核 + 116 / 199 的注册/on_power；`m114_perm` 保留给外部 h2288.cpp），`mmc3_variants_carts.h` 只剩 `Mapper116Cart` / `Mapper199Cart`，registry 406 回退改 `Mmc3RustCart`。② **证据链**：25 个 MMC3 金标逐字节不变（`mmc3.bin` 17 B + 24×16 B）；`mapper_byte_diff` 175 案 169/6/0；`mapper_mmc3_p2_test` 40/0（4 / 165 / 134）· `mapper_mmc3_p3_test` 73/0（全族注册 / 25 金标 / 读 handler / 双路径交替装载 / UNIF sentinel）；M1–M7 变异体全红还原。③ **框架扩容（P1，ABI rev 4 → 5）**：`MAX_PLAN_OPS` 16 → 32（Plan 388 B）· op kind 16–21（SetChr1r / SetChr2 / SetChr4r / SetPrg4r / IrqBegin / IrqEnd；kind 9/10 继续拒绝）· handler id 22 `ANull` + 23–54（MMC3 写/读 handler 全表 static_assert）· `MapperInit` 64 B + cells 表（上限 24）· 进程级 cell（`mmc3opts` / `isRevB`，Q5=a 同址）· `MapperSpec` 52 B（crc32 / prg_kb / chr_kb / wram_kb / unif_chrram / split 标志）· `fceux11_mapper_event`（HBlank / PpuChrRead）+ HookHolder · 表驱动 `MapperBoard` / `Family` 分派与共享桥模板 `mapper_rust_bridge.{h,cpp}`；`StateCells::add_view`（EXPR 注册长度 = legacy AddExState 长度、后备 8 B）。④ **语义/口径**：M49/M52 冗余首 reset 与 M245 FixCHR 内重复 FixPRG 等价合并（守住 32-op；全 42 板码 plan ≤32，165 最坏 30）；M205 CartBW 空操作省略；Close 不立即释放 WRAM / CHR（下次 init 释放）；196 / 197 / 361 / 366 首次获 16 B 状态体；P0 §B.2 八条文档订正全部落地（含 tests.json 标题、AGENTS datalatch 40/615、历史 addrlatch 行数注记）。⑤ **P4 双路径**：legacy 内核保留给 28 个外部 .cpp（27 板文件 + `mmc3_base_cart.cpp`；116.cpp 例外），外部板迁移计划已立项（`docs/history/plans/FCEUX11-外部MMC3派生板迁移-构建计划-2026-12-20.md`，未开工）。⑥ **收口（r9，2026-12-21）**：CHANGELOG `[2.1.4]` · 版本 **v2.1.4**（PATCH 3→4，NUMERIC **20104**，version.h / CMakeLists / readme 徽章同步）· 本计划移入 `docs/history/plans/`；`web/` 按业主指示未改；未 tag / 未 Release / 未 push。**终态门禁**：构建 EXIT=0 · license 680/58 OK · `ctest -LE perf` **70/70**（67 + P1/P2/P3 3 项）· mapper crate **177/0** · golden 64/615/47/219 · byte_diff 175 案 169/6/0 · `mapper_load_test` PASS（A1 43）· `unif_load_test` 54/0。 |
| `docs/history/plans/FCEUX11-外部MMC3派生板迁移-构建计划-2026-12-20.md` | **在途 · P3 进行中（… r4 P1 完成 → r5 P2 完成 → r7 P3 已迁 9 板，G7 17 → 7）**：把 `mmc3.cpp` 之外的 **28 个 legacy MMC3 调用方**迁到 Rust、最终删除 legacy 内核。**P0（清点 + 锚 + 冻结）已完成**（结果见计划 §十一）：① **逐文件清点表**（29 个文件 × Init/入口/内核四参/wrap/写窗口/读 handler/Power·Reset·Close/ex-state 标签/注册/分组）；② §2.3/§2.5/§十 十二条**逐条核定**（`HP898F` 不存在 · `BSXXXXR_Init` 不被 bmap 引用 · 全仓 **0 个 `.unf` 夹具** · `mmc3.h` 导出面在 28 文件外**零代码引用** · `ines_bmap.h` 真实路径是 **`src/ines_bmap.h`**）；③ **基线冻结**：ctest **71/71** · mapper crate **177/0** · f11qa crate **184/0** · byte_diff **176 案 171/5/0** · `golden_mapper/` **154**；④ **补锚**：新增 byte-diff 的 `--generate <name>` 捕获通道（必须显式给名、既有金标不覆盖）⇒ 捕获 `mapper14.bin` + `mapper199.bin` + 新增 `mapper199` 一案；新增**外部板冻结指纹**（`tests/fixtures/golden_extmmc3_fingerprint.txt`，**32 板 × 11 步**，另起进程重放 **361/0**）；⑤ 入批顺序与 **14 条变异体**冻结；⑥ **计数同步清单** 10 项（已同步 8 / 待 D2 1 / 待收口 1）。⚠️ **两条新事实**：**208/219 今天完全不可达**（无 UNIF 板名 ⇒ 板级 Init 一次都不跑 ⇒ **装载可达性被 D4 阻塞**）· **116 与 199 状态机不同 ⇒ 不可合并**（⇒ D3 的 A 选项不成立）。**r4 追记（2026-12-23，P1 已完成）**：**分组①三板（`603-5052` / `a9746` / `kof97`）已迁 Rust**——⚠️ **开工前先修了一个 P0 锚缺陷**：指纹 harness 把 board-specific 写地址按**十进制**解析（"4020:01" → $0FB4），致 603-5052 的保护寄存器从未被锚到、"C000:01" 被静默丢弃 ⇒ 改为十六进制解析 + 新增 `$4020` 读回步骤并在 legacy 上重捕获（断言 361→**363**）；三板 Rust 板码 **238 / 219 / 317**（KOF97 取 306–316 之后的 sentinel），三个 legacy 板文件缩为蹦床（GPL 头保留、文件不删），新增 handler id **55–59**（四处同步）；**不新增任何注册** ⇒ iNES 238/219 仍在 A1 名单 43 ⇒ **装载行为零变化**（业主裁决「直接迁 219」）；**G7 守卫收紧为显式 25 文件名单**。读数：构建 EXIT=0 · `ctest -LE perf` **71/71** · mapper crate **181/0**（+4 锁）· 指纹 **363/0**（Rust == legacy 捕获）· byte_diff 176 案 171/5/0 未动 · golden 154 未动。⚠️ **两个本地构建坑**：**预编译头不跟踪生成的 `src/rust/fceux11_rust.h`** ⇒ 改 ABI 头后必须重建 PCH（否则 C++ 侧报「未声明的标识符」而 cargo 侧是绿的）；**构建被中断后 CMake 断言** build.cc:435 ⇒ 重跑 `cmake -S . -B build` 即可。**r7 追记（2026-12-24，P3 已迁 9 板）**：P3a `8in1`/`830118C` · P3b1 `121`/`187`/`199` · P3b2 `411120-c`/`10-24-C-A1`/`super24`/`8237`+A · P3c-1 `hp10xx` 已迁 Rust，**G7 17 → 7**；锚先行（5 个读回点重捕获 **370/0**）；handler id 72–89；`199` 的 `fix_chr` 超 32-op 按 M14 手法剪枝、`hp10xx` 的 Power/Reset 超 32-op 按等价最终状态剪枝；`mapper_load_test` 199 种子检查改读 Rust `EXPR` cell。**r8 追记（2026-12-25，P3c-2 完成）**：`t-227-1` / `fk23c`(+A) 已迁 Rust（板码 328 / 176 / 329），**G7 7 → 5**；锚先行扩展指纹并 legacy 重捕获 **370 → 396/0**；新增运行期字节访问器（`fceux11_mapper_mmc3_reset_flag`，t-227-1 `reset_flag` 非 cell 非存档）与 Init 参数注入（`MasterRomInfoParams["bonus"]` → `fceux11_mapper_mmc3_set_prg_mask`）；handler id 90–93；顺带修复 P3c-1 `hp10xx` 的 `SetChr8` 字段错位（bank 在 `a`、执行器读 `b`）并补锁；变异测试实跑 Rust M1–M10 + C++ C1 全红还原。读数：构建 EXIT=0 · ctest 71/71 · 指纹 396/0 · mapper crate 194/0 · f11qa 184/0。**r9 追记（2026-12-25，P3d-1 完成）**：`et-4320`（BMC810131C，板码 330）/ `BMW8544`（板码 331）已迁 Rust，**G7 5 → 3**；锚先行增补指纹并 legacy 重捕获 **396 → 403/0**；新增 ABI **`fceux11_mapper_read`**（读 handler 发 plan：BMW8544 低区总线锁存 EXPREGS + FixCHR(cmd & 0x7F)）与 et-4320 运行期 PPUCHRBus 字段 + PPU 钩子事件；handler id 94–96；变异测试实跑 Rust N1–N8 + C++ C2 全红还原。读数：构建 EXIT=0 · ctest 71/71 · 指纹 403/0 · mapper crate 195/0 · f11qa 184/0。**r10 追记（2026-12-25，P3d-2a 完成）**：`bs4xxxr`（`BS-400R`/`BS-4040R`，板码 332/333）已迁 Rust，**G7 3 → 2**；锚先行增补指纹并 legacy 重捕获 **403 → 411/0**；保留**双重 `WRAM` 注册**（kernel WRAM + generic cells 后的第二 `WRAM` cell，桥层把 chip 0x10 映射到第二块）；实现 HiWrite pointer=`cmd^V` 与 LoWrite E3 门控/E3 bit4 特殊模式；handler id 97–98；变异测试实跑 B1–B9 全红还原（B8 首轮存活后补断言杀死）。读数：构建 EXIT=0 · ctest 71/71 · 指纹 411/0 · mapper crate 196/0 · f11qa 184/0。**r11 追记（2026-12-25，P3d-2b 完成）**：`coolboy` 三 Init（`COOLBOY`/`MINDKIDS`/`AA6023`，板码 334/335/268）已迁 Rust，**G7 2 → 1**；动态 chr/wram/prg_banks 尺寸；电池时 `FLST/FLBA/FLBV/CFIM/FLAS` 五块 + CFI(0x11)/Flash(0x12) 映射与 `addSaveGameBuf`；Flash 状态机逐字移植；handler id 99–101；链接塌陷修复（桥 volatile keepalive 指向 `GenMMC3Power` 直至 P3e）；变异测试实跑 C1–C4 全红还原。读数：构建 EXIT=0 · ctest 71/71 · 指纹 411/0 · mapper crate 197/0 · f11qa 184/0。**r12 追记（2026-12-25，P3e 完成，G7 == 0）**：`116`（D3-B）的 `Mapper116Cart::on_power` / `kMapper116Register` 迁回 `116.cpp`，`Mmc3BaseCart` 去 legacy 调用改薄基类，移除桥 keepalive；G7 守卫显式空表。读数：构建 EXIT=0 · ctest 71/71 · 指纹 411/0 · mapper crate 197/0 · f11qa 184/0 · **G7 == 0**（P3 出口达成）。变异：`mmc3_base_cart.cpp` 回注 legacy token ⇒ G7 红→还原→绿。**r13 追记（2026-12-25，P4 完成）**：legacy MMC3 内核与旧头导出删除，`Mapper199Cart` 移除，探针不再引用 legacy 静态量；G7 守卫断言内核符号全部不存在；版本 **v2.1.5**（NUMERIC 20105），CHANGELOG `[2.1.5]` / CMake / readme 同步。读数：构建 EXIT=0 · license 680/58 · ctest 71/71 · 指纹 411/0 · mapper crate 197/0 · f11qa 184/0 · **G7 == 0**；P4-M1/M2/M3 变异全红还原。**未更新 `web/`；未 tag；未 Release。** |
| `docs/history/plans/FCEUX11-外部MMC3派生板迁移-构建计划-2026-12-20.md`（**r5 · 2026-12-23 · P2 完成**） | **分组②八板（`158B`/`189`/`208`/`F-15`/`h2288`/`sa-9602b`/`sheroes`/`sl1632`）已全部迁 Rust**，与 legacy 捕获**逐字节一致**（指纹 **365/0**），**G7 调用方 28 → 17**（P2 出口达成）。⚠️ 本轮先修了一个**锚的缺陷**再迁板：legacy 的 `BMCF15Power` 等板**不清文件级全局** `EXPREGS`/`DRegBuf` ⇒ 它们的初值来自上一个板的残留（探针一进程连跑 32 板），而 Rust 每 context 清零 ⇒ 探针改为**每板 Init 前清零 legacy 共享寄存器**并**重捕获**（301 步 / 365 断言）⇒ F-15 的行从 bank 2/3 变回真实初值 bank 0/1（KOF97 的行随之更正，其余 30 板逐字不变）⇒ 夹具从此「每板独立」；探针另补 **SHERO 的 `$4100` 读回**（读回步骤移到 reset 之后）。P2b 的 Rust 落法（`sheroes` 的 CHR-RAM + `DIPSW` cell、`sl1632` 的 6 个命名 cell 与 32-op 容量处理）见计划 §十四。另新坑：**ninja 不跟踪被 include 的头文件**（把探针头列入目标源码也无效）⇒ 改头后**必须 touch 对应 .cpp**。详见计划 §十三 / §十四。 |
| `COPYRIGHT_AUDIT.md` §5 | Rust vendor 树在 `src/` C/C++ 扫描范围之外的归属声明 |

> **NES 侧**（v2.0.2 线）的计划文档已重组为两份，**均在 `docs/history/plans/`**：
> **已完成**部分见 `docs/history/plans/FCEUX11-v2.0.2_DEBUG与性能优化-已完成项归档.md`
> （事实源，内容冻结），
> **未完成**部分见 `docs/history/plans/FCEUX11-v2.0.2_残留精度与调试待办-review报告.md`
> ——⚠️ **那份是 2026-11-08 的快照**，已在 v2.0.3 收口后逐条复核，
> **当前状态以 `docs/history/plans/FCEUX11-v2.0.4_残留精度与调试待办-构建计划.md` 为准**（已随 v2.0.4 发布归档，内容冻结）。
> ⚠️ **`docs/plans/` 现有在途计划：mapper 全量 Rust 迁移**（`docs/plans/FCEUX11-mapper全量Rust迁移-构建计划-2026-12-26.md`，**P0 已完成 r5**，Q1–Q9 已裁决，交付物与逐板矩阵同目录）—— **P0 只改文档与探针脚本，产品源码零改动**；P1 起才动框架。外部 MMC3 派生板迁移计划已归档（`docs/history/plans/FCEUX11-外部MMC3派生板迁移-构建计划-2026-12-20.md`，**已收口归档（r13：P4 完成，版本 v2.1.5；G7=0）**，承接 MMC3 主计划的 P4 过渡岛）：MMC3 家族（41 个 Init）Rust 迁移与框架扩容计划已于 2026-12-21 收口归档至 `docs/history/plans/`（见治理文档表，随 v2.1.4 收口）；addrlatch 族（23 板）Rust 移植计划已于 2026-12-17 收口归档至 `docs/history/plans/`（随 v2.1.3 收口）；datalatch 族（mapper 2/3/7/13）Rust 移植计划已于 2026-12-12 收口归档至 `docs/history/plans/`（见治理文档表）；此前 v2.0.9 的构建计划（第三方审计 V2 整改 + CI 收敛）已于 2026-11-25 随 v2.0.9 收口归档；v2.0.8 的三份计划（主计划 + 批 2 / 批 3 专项）已于 2026-11-24 随 v2.0.8 收口归档。更早已清空（v2.0.5 已随发布归档，2026-11-18；遗留问题盘点 / F11QA 评审稿 / PGO 立项材料三份已于 2026-11-19 归档；v2.0.5 音视频稳定性两份亦于同日阶段 3 收口后归档）；在途计划放 `docs/plans/`，收口即移 `docs/history/plans/`。
> 三者与 GBA 线无关，别混。

## GBA 与本体的关系（用户裁决 2026-10-01，动 GBA 之前先读这段）

这一节的每条都是**硬约束**，不是偏好。完整表述见计划 §十 不变式 9。

1. **GBA 不接入任何质量检测系统。** F11QA / KagamiQA / jsmolka 都不是它的对象。
   **它不是 S2 出口的门禁，2.0 GA 也不以 GBA 精度为条件**（原 §8.2 第 2 条已作废，见 r42）。
2. **长期 Alpha，不阻塞本体发版。** GBA 的进度、缺陷、半成品都不得成为本体发版的门槛。
3. **与 NES 侧最大化解耦。** 任何「为了 GBA 而改动 NES 既有行为」的做法一律不做。
   宁可**复制一小段**呈现代码，也不泛化 NES 那段（计划 §十 不变式 2 的 r41 改写）。
4. **它的出口判据只有两条**：`ctest` 不回归（33/34），以及它自己的锁测试。
5. **允许的耦合只有这五条**：① 同一进程 / 模拟线程 / 窗口 / 声卡；② 每帧循环里的那一个
   分支；③ `WriteSound` 写入接口（环按**设备**尺寸配，不按机器配）；④ 限速的基准帧率取值；
   ⑤ 打开 ROM 对话框的过滤器条目。
6. **红线**：NES 侧的帧池、纹理、缩放数学、调色板、调试器内存映射、cheats、TAS、NSF、
   录像**不得出现 GBA 引用**。GBA 会话下这些按不变式 7 显式声明为不可用。
7. **由 `src/rust/src/gba/decoupling.rs` 的三条守卫强制**：C ABI 的调用点必须恰为一个文件；
   任何提到 GBA 的 C/C++ 文件必须在显式白名单内；**限速与声卡的四个文件必须不含任何
   GBA 命名**。**加一个 GBA 引用就会变红** —— 新触碰点必须在那份白名单里显式登记，
   与加代码同一个提交。

## 当前进度（2026-10-07）

> ⚠️ **本节只覆盖 GBA（v2.0）线。NES 侧的工作在
> `docs/history/plans/FCEUX11-v2.0.2_DEBUG与性能优化-已完成项归档.md`**（v2.0.2 =
> DEBUG 与性能优化的**已完成**项，事实源）与
> `docs/history/plans/FCEUX11-v2.0.2_残留精度与调试待办-review报告.md`（**未完成**项）——
> 独立排期，**不要**与本节的 GBA 阶段表混读。

| 阶段 | 状态 |
|---|---|
| S0 / S0' / S1a-0 / S1a-1 / S1b / S1c | ✅ 已完成（S1c：认领 16 个号码） |
| S2-a 生命周期 + 帧缓冲 + 水印 | ✅（r32） |
| S2-b1 音频 ABI | ✅（r35）—— 分数采样落地 |
| S2-b2 savestate 导出 | ✅（r37）—— 读档走自带 16 MB 栈的工作线程 |
| S2-b3 RTC | ✅（r38）—— 芯片级锁测试，7 个字节全断言 |
| S2-c 真实指令流自建门禁 | ✅（r33） |
| S2-b4 阶段 1 装载 / 输入 / emu 循环分叉 | ✅（r40） |
| S2-b4 阶段 2' 画面 | ✅（r44）—— GBA 自己的帧缓冲 + 纹理 + 3:2 信箱 |
| S2-b4 阶段 3' 音频排空 + 限速 | ✅（r45）—— 限速切到 59.7275 |
| S3-1 电池存档（`.srm`） | ✅（r46）—— 读写通路 + 手动覆盖存档类型 |
| S3-2 L/R 按键绑定 | ✅（r47）—— 读原始 scancode；绑定表仍硬编码 Z/X |
| S3-3 即时存档的 C++ 侧接线与菜单 | ✅（r48）—— 分支落在 `FCEUSS_Save`/`FCEUSS_Load` |
| S3 余项 | ⬜ RTC 的 C++ 接线（ABI 已有、零调用）、`gba_set_save_type` 无 UI |
| S4 手工实测 | 三轮已做（r49/r50/r51）：BIOS 启动序列、三 viewer GBA 分支、铺满与键位三个 P0 均已修。**SMA4 出画面**（语言选择，r51）。**MKSC 白屏已修（r56）**：根因是 SWI 停机唤醒的 IRQ 返回地址差一个流水线宽度、唤醒重执行 SWI 吞掉续接点（r53 ⑧ 第二卡点；SMA4 不受影响的原因——工作在 IRQ 处理器侧——亦已查明）；探针确认解除强制空白（DISPCNT 0x1E40、IE 0x2005、真调色板），**v2.0.1 P0 复跑已到标题画面**（harness 1200 帧，逐帧哈希每档都变 = 真跑非冻帧；ROM 由用户 2026-10-06 补路径，副本在 `Research_only\gbatech\mksc.gba`）。**进赛可玩性仍待手测确认**。清单内其余游戏未测 |
| v2.0.1 P0 | ✅ ARM 模式 SWI 编号修成 bits 16-23（此前读低字节 = 每次 ARM BIOS 调用都变 SoftReset，ARM 模式程序自复位卡死）。**修的同时发现本仓库两处 ARM SWI 编码器（`gate.rs` / `swi/mod.rs`）与缺陷同错**，246 项锁测试在缺陷存在的整段时间里全绿 —— 门禁曾是错误信念的镜像。两处编码器已一并改正，新增 2 条锁测试，两个方向都做过变异验证。详见 v2.0.1 计划 §二 / §十一 r1 |
| v2.0.1 P0–P4 | P0 ✅ ARM SWI 编号（r1）；P2 原范围取消、改向调查关闭（r2–r8）；线 B 指令计费 ✅（r12）；P4 定时器 ✅（r21/r22，AGS TIMER 三项全过）；线 A ✅（r26）；P5 模型侧关闭（r10/r11/r14）；**P3 预取 ✅（r34）**——预取命中判据从 `last_used_address` 换到 `last_opcode_fetch`（数据访问不再打断命中），AGS **24/33 → 25/33**，`PREFETCH BUFFER` 两档读数 24/51 精确。AGS 当前 **25/33** |
| v2.0.1 P1 | 🔧 **计时已落地并验收（r36）**：`TimeDmaToAndFromMemory_U16/U32` 检查 = 源固定读运行中的 TM0、逐半字等差步长校验（步长 = 源访问+目标访问）。缺陷 = DMA 期间定时器冻结 + 缺 +3 起始；修复 = `drain_clocked_peripherals()` 抽取 + `run_dma_block` 块首 +3、每单元前排水。**五个 MEMORY 测试全部转绿（MEMORY 9/9），AGS 25/33 → 30/33**。剩余 `DMA DISPLAY START`（timing=3 触发未实现）与 `DMA PRIORITY`（通道仲裁）是新失败面，各需自己的 RE，记入长尾 |

**导出符号 34 个**（S3-3 零新增）：探针 6 + 生命周期/帧 10 + 音频 5 + savestate 3 + RTC 2 + 输入 2 + 电池 6。
**GBA 锁测试 249 项全绿 + vendor 核心自测 242 项全绿**（**21 条 `#[ignore]` 的测量/诊断工具**：root crate 19 = save.rs 2 + frame.rs 6 + waitprobe.rs 10 + cartprobe.rs 1，vendor 2 = gba-core timers；r37 栈探针、r48 体积探针、S4 的探针与差分转储、v2.0.2 P0 的 M2 帧导出计时探针 `measure_frame_export` 等——完整触发方式见 `docs/tech/gba_probe_howto.md`；r56 新增 1 条唤醒返回地址锁测试，v2.0.1 P0 新增 2 条 ARM SWI 编号锁测试；P2 先行工作项在 `gba-core` 侧新增 2 条 WAIT 期望值测试 + r5 的 2 条半字载入宽度测试 + r12 的 4 条 fail_to_pass 指令周期测试 + r17 的 1 条 AGS 四档分频测试 + v2.0.1 P4 的定时器锁测试 + **r34 的 1 条预取窗口锁测试**——AGS 例程 48 字节内嵌、断言字面量 24/51、变异两向可红）。

> **C3 更正（2026-11-05，v2.0.2 P0/P1 后）**：旧文「7 条 `#[ignore]`」与「248 项」均为过时计数，实测 21 条 / 249 项。另注：decoupling/gate/waitprobe 的守卫与探针**全部 `#[cfg(test)]`**，常驻开销为零——它们不构成运行期强制。

> 🔴 **GBA 卡带兼容性线已在途（2026-11-08，v2.0.3）**：计划见
> `docs/history/plans/FCEUX11-v2.0.3_GBA卡带兼容性优化计划.md`。动 GBA 兼容性的代码前**先读它的 §一**——
> 那里有**已确认的三条根因**（未实现 BIOS SWI 落到 stub 的 `b .` 自旋 / vendor 核 panic +
> release `panic="abort"` ⇒ 闪退 / 存档芯片模型不完整）与**被否证的两个假设**
> （「DMA 时序 3 没实现」「Flash 容量映射错」——**都别照着做**）。
> ⚠️ 计划里的位级格式一律取 **GBATEK 权威快照**（计划附录 A）——
> **不凭记忆写位级格式**，本轮已因此翻车两次。
>
> ✅ **S1-a 的 Step 0–5 已完成（2026-11-09，v2.0.3 r4/r5）**：9 条最小可复现夹具
> （**7 条会红** + 2 条绿锁）已落在 `src/rust/src/gba/fixtures/{swi,oam,backup,rom}.rs`
> （公共底座在 `fixtures.rs`），每条都做过**双向变异验证**；另有 3 条常驻守卫
> （G1 孤儿 ignore / G2 夹具集合完整性 / G4 复现器存在性与归属）。
> ⇒ **GBA 锁测试 249 → 262**（+8 编码器自检 + 2 绿锁 + 3 守卫），**26 ignored**
> （19 个测量工具 + **7 条复现器**）。
> ⇒ **复现器用 `--ignored` 跑，且必须逐条为红**；但**必须带夹具域过滤**
> （`cargo test … --lib gba::fixtures:: -- --ignored`）——不带过滤会把 19 个
> 需要真卡带的测量工具一起拉进来。
> ⇒ **夹具断言写「目标行为」**（修复后成立），**不是**缺陷当前行为；且取值必须让
> 差异可观测（区分半字/字存取要用**高半字非 0** 的值或哨兵）。
> ⇒ ⚠️ **两个坑**：① 变异验证的**还原腿会假红**（还原源文件不更新 mtime ⇒ cargo
> 跳过重建 ⇒ 跑的是上一轮变异版的二进制）⇒ 还原处必须刷新 mtime；
> **⚠️ r15 补一层（2026-11-14 实测）**：`Copy-Item` **会保留源文件时间戳** ⇒ 用它做
> 「还原」时 mtime 不会被刷新 ⇒ **同样假红**（本轮就中了一次：还原后锁仍红，
> 实际跑的是变异版二进制）⇒ 还原要么用 `git checkout -- <file>`（会刷 mtime），
> 要么还原后**显式刷新 mtime**（`(Get-Item $p).LastWriteTime = Get-Date`）再重建；
> ② **多个 worker 并发改同一个 vendor 文件会互撞** ⇒ 共享 vendor 树的变异验证
> 必须串行或用隔离副本。
>
> ✅ **S1-b 探针改造已完成（2026-11-10，v2.0.3 r6）**：§2.3 六项（verdict 通道化 / SWI
> 陷阱记录 / `gba_step_frame` catch_unwind / 输入注入 `GBA_PROBE_INPUT` + `GBA_PROBE_ONLY`
> / 窗口与「PC 连续 N 帧不变」可配 / `probe_what_one_frame_changes` 忙等开窗）全部落地，
> 只碰 `cartprobe.rs` / `frame.rs` / `swi/mod.rs`；fixtures/ 与 vendor 树零改动。
> ⇒ **GBA 锁测试 262 → 264**（+2 常驻锁：`special_timing_wording_is_channel_aware`、
> `a_core_panic_in_step_frame_is_caught_and_readable`——后者断言完整恢复周期：
> panic→STATE / 读数 / 下一帧 NO_ROM / 毒锁下重载成功且新机器跑通），**26 ignored 不变**；
> 复现器仍 7 红；vendor 242 / debug 93 / media 52 / `ctest -LE perf` 36/36 全绿。
> 7 张卡基线（240 帧窗口）**零 panic、零未实现 SWI**（故障点在更深处）；Dragon Ball
> 注入证明游戏对输入有响应、「按键后卡死」未复现（交 S3-b/S3-c 用同一工具追）。
> ⇒ ⚠️ **三个工具链/并发事实（细节见计划 §九 r6）**：① **`cargo test --release` 仍是
> unwind**（`panic="abort"` 不作用于测试目标）——fixtures/oam.rs 注释的相反说法被否证；
> ② **格式化 panic 的 payload 不可 downcast**（rustc 1.96，`is::<&str>()`/`is::<String>()`
> 双 false）⇒ panic 读数必须走 hook 的 `PanicHookInfo::payload_as_str()`（hook + thread-local
> 是 fixtures/oam.rs 已验证的模式）；
> ③ **match scrutinee 自死锁**——`match m.lock() { Err(_) => m.lock() }` 的 scrutinee
> （内含 guard）活到 match 结束 ⇒ Err 臂内对同一互斥量再 lock = 自己等自己；毒锁恢复一律
> **先 bind 再 `into_inner`**，不许在 match 臂内重入同一锁（初版 with_machine 正中此坑，
> 全套件 12+ 测试排队挂起；也解释了旧 `try_lock` 恢复为何是死代码）。
> ⇒ ⚠️ **bat 编码坑（补录）**：`.bat` 文件里写中文路径会被 cmd 按 OEM 码页读成乱码
> ⇒ 含非 ASCII 的环境变量（探针目录 / 过滤 / 注入）一律**从 bash 侧传入**，bat 内不放
> `set` 行。
>
> ✅ **S2-a 已落地（2026-11-10，v2.0.3 r7）**：vendor 的两个可达 panic 点
> （`object_attributes.rs` 的 OAM attr0 **shape=3 / gfx mode=3**）改为映射 **`ObjMode::Disabled`**
> （真机语义：精灵不显示）——§1.2.2 的「闪退」根因消除；§3.1 表其余条目按 r2 判定
> **不可达、不动**（业主裁决按 r2 收窄）。
> ⇒ vendor 补丁 **27 → 28 处、5 → 6 个源文件**（ATTRIBUTION §3.2.12，#30）。
> ⇒ **复现器 7 → 5**：`oam_bad_shape` / `oam_gfx_mode3` 摘 `#[ignore]` 转常驻绿锁
> （`assert_treated_as_disabled` 双对照设计直接成立），守卫 G4 集合同步收窄；
> **根 crate 264/26 → 266/24**，vendor 242 / debug 93 / media 52 / `ctest -LE perf` 36/36 全绿，
> 7 卡基线复跑零回归（verdict 与 r6 逐字一致）。
> ⇒ **S1-b 的 Lock B 改造为注入式机制锁**（业主裁决）：OAM 触发器随修复退役，改名
> `a_frame_panic_is_caught_and_the_machine_recovers`——`#[cfg(test)]` 的
> `INJECT_FRAME_PANIC` 在 `gba_step_frame` 的 machine body 内注入 panic（与 vendor panic
> 同一条 unwind 路径，release 编译期消失）；断言链不变（STATE / 读数 / NO_ROM /
> 毒锁下重载成功）。变异两腿双向可红（shape 映射改回 panic ⇒ oam_bad_shape 红；
> gfx 映射「只回 Normal 不置 Disabled」⇒ oam_gfx_mode3 红）。
>
> ✅ **S2-b 已落地（2026-11-11，v2.0.3 r12）**：stub BIOS 的 SWI 向量从 `b .` 自旋改为
> **`MOVS PC, LR`**（`0xE1B0F00E`）——未实现 SWI 从「机器冻结在 BIOS 0x08」变「返回 +
> 记录」，ARM 与 Thumb 双路夹具实证（Thumb 返回经 SPSR 恢复 THUMB 态）。
> ⚠️ **计划 §3.2「寄存器默认值按 mGBA」口径已修正**：mGBA 源码不在本机
> （`Research_only/` 已不存在），改按 **GBATEK SWI ABI 自建依据**（`:192058-192062`：
> R2,R4-R14 保持不变 ⇒ 全寄存器保留、零编造返回值）；GBATEK 行号链独立确认
> `MOVS PC, LR` 处方（ARM LR=PC+4 `:185686`、Thumb LR=PC+2 `:189222`）。
> ⇒ **两条把缺陷锁成预期行为的测试已按 §1.2.1 预告改写**：
> `abort_vectors_park_and_the_swi_vector_returns`（abort 向量仍 park——那是真异常）与
> `an_unclaimed_swi_returns_and_is_recorded`；**生产侧记录器** `note_unimplemented_swi`
> （每号首次 `eprintln!` + 常驻计数，vendor 自答 6 号不计入；跨 ABI 暴露为延后项）。
> ⇒ **复现器 5 → 3**（`swi_unimpl_1a`/`swi_unimpl_16` 转常驻绿锁），夹具 9 → 10
> （新增 Thumb 绿锁）；**根 crate 266/24 → 270/22**，vendor 242 / debug 93 / media 52 /
> formats 153 / `ctest -LE perf` 36/36 全绿；7 卡基线逐字一致；变异 M1–M4 逐腿双向可红。
> ⚠️ **新坑**：ARM `BX` 基字 bits 7-4 必须是 `0001`（`0xE12FFF10|rm`），写成
> `0xE12FFF00` 会被 vendor 解码劫走当 MSR——「注释写对位段、常量写错」要靠 disasm 实证抓。
>
> ✅ **S2-c 已落地（2026-11-11，v2.0.3 r13）**：`gba_load.cpp` 每帧步进的错误码从
> 「静默吞掉」改为**去重日志**（同码 streak 只报首帧、码变再报、干净帧/新会话清闩；
> 走 `FCEU_printf`＝stdout + 消息日志 dock，**刻意避开 `FCEU_PrintError`**——它下游是
> 弹窗）。不弹窗/不崩/不卸载，语义对齐 r6 的 catch_unwind 恢复机制；release
> （panic="abort"）下 STATE 不可达，日志读者是 debug/探针构建。**红线 2 的容错读数自此
> 在 C++ 侧也有落点。**
>
> ✅ **S3-a 第一批已落地（2026-11-11，v2.0.3 r15）**：BIOS SWI **`0x16`/`0x17`/`0x18`**
> （diff unfilter）**有真实现了**——新 bus-free 模块 `src/rust/src/gba/swi/unfilter.rs`
> + `swi/mod.rs` 的 `serve_diff_unfilter`。
> ⇒ `0x16` = 8 位单元/逐字节写；`0x17` = 8 位单元/逐半字写；`0x18` = 16 位单元/逐半字写。
> ⇒ 依据 = **GBATEK 快照**（`:192251-192253` 号段、`:192804-192867` 契约、
> **`:192826-192827` 它自己的示例向量**）**+ mGBA 的 `_unFilter`**（`src/gba/bios.c:903-946`，
> 经代理取回，**只读格式不抄代码**——唯一说清「哪号读 8 位单元、哪号存半字」的来源）。
> ⇒ 夹具 `swi_unimpl_16` **改写**为 `swi_diff8bit_unfilter_wram`（`0x16` 有了实现，
> 「未实现 SWI」的锁名与前提都不再成立），新增 `swi_diff8bit_unfilter_vram`（`0x17`）与
> `swi_diff16bit_unfilter`（`0x18`）；期望值取 **GBATEK 公布的 10 11 … 19** 那一行，
> **不是**拿实现的同一套算法重算（测试与实现同错是本项目栽过两次的坑）。
> ⇒ **GBA 锁测试 270 → 280**（+8 单元锁 +2 端到端夹具），夹具集合 **10 → 12**
> （红复现器仍 3 条：S3-b ×2 + S3-d ×1，本轮未修）。
> ⚠️ **两条如实登记**：① **size 字段按字节**在 GBATEK 里**没有明说**（它只写
> 「24bit size after decompression」）⇒ 依据是「与 LZ77 同款头部 ⇒ 同款口径」+ mGBA 的
> `remaining = header >> 8`；② `0x16` 的落点是 WRAM ⇒ **它的写宽度不可观测**
> （字节写与半字写在 WRAM 同结果），宽度由实现与 mGBA 参照背书 —— `0x17`/`0x18` 的落点
> 改用 **VRAM** 正是为了让它可观测（vendor 对 VRAM 字节写会复制/丢弃，bus.rs:1235-1262）。

> ✅ **S3 已收口（2026-11-12，r16 只读 RE + r17 实施批）——四条计划前提被权威来源证伪，实际落地比计划小而准**：
> ① **ROM 窗口「要镜像」证伪**（GBATEK `:14046` "Normal ROM Cartridges ... are NOT mirrored"，mGBA/melonDS 同判）
> ⇒ vendor 现状正确，`rom_window_mirror` 改写为**开放总线绿锁**（字节/半字/字四腿，期望值独立拼装）；
> ② **mode 4 index 0「缺陷」证伪**（GBATEK `:3198`：bitmap 模式 Color 0 = backdrop 透明，vendor 正确）⇒
> 改加 **OBJ-behind-BG2 防回归锁**（直接断言 index0==palette[0] 无牙：backdrop 色就是 bg_palette_ram[0]）；BG2 门控同为误报；
> ③ **flash 状态寄存器证伪**（GBATEK 命令集无 0x70、pret 反编译的 SDK 驱动 PollFlashStatus = 阵列字节读 + DQ5 超时位、
> mGBA/VBA-M 同）⇒ `0x0E000006/7` 真语义 = 回读，`flash_status_reg` 断言反转为绿锁；E2 EEPROM 走 **D1 动态容量**
> （ID 串 nnn = 库版本不携带容量 `:8521`；512 B 起步、高位访问懒扩 8 KB 封顶；旧 32 KB `.srm` 前 8 KB 无损迁入，>8KB 尾段 = 旧掩码下的 0xFF，一次性丢弃）；
> ④ **FireRed「GPIO 先读后写」线索证伪**——真根因 = **游戏自身 init 时序竞争**（影子寄存器 apply 链、DISPSTAT bit3
> 300 帧未开闸；加速时钟对照跑：apply 执行 ⇒ 游戏活；忙等地址是 `0x0300310C` 不是旧读数的 `0x030030FC`），
> 属精度范畴 **转长尾**。**✅ r19 追记：r17 的 `0x01` RegisterRamReset 强制空白（GBATEK `:193540-193541`）
> 被双向变异定位实证为让 FireRed 越过该竞争的确定性触发点**——7 卡基线里 6 张逐字不变、唯独 FireRed 从
> FROZEN 变 48 变化帧 + 音频 DMA 激活；摘掉 DISPCNT 写入立即回 FROZEN、还原即复现 ⇒ 机器判据「出画面」达成；
> **✅ r20（2026-11-12）：业主人工实测确认 FireRed 已兼容**（发布构建 `main` @ `45fec33`，
> 实测目录 `C:\Users\ikrx2\Desktop\v2.0.3实测依据`）——是**越过**该竞争，不是修好它，
> 竞态长尾条目保留。**真落地**：S3-a 第二批 4 号（`0x19`/`0x1F`/`0x25`/`0x27`，全 GBATEK 有据）+
> `0x01` RegisterRamReset 补 DISPCNT 强制空白；**mode 5 页面翻转修复**（vendor `layer_2.rs`）；**`apply_state` 潜伏缺陷**
> （读档后 ROM/BIOS/backup_type 三者全空 ⇒ 真实游戏读档致命；vendor 的 `redetect_backup_type` 全仓零调用）
> 修为三条语句 + 锁（**新已知限制**：手动 `gba_set_save_type` 覆盖随读档被 redetect 还原为检测值——vendor doc 既定语义）；
> `try_read_word` 越界臂快路径契约修复（总线级值前后逐位相同）。
> **声音家族 12 号（`0x1A`–`0x1E`/`0x20`–`0x24`/`0x28`/`0x29`）与 `0x2A` 维持 S2-b 兜底 + 已知限制**——
> mGBA HLE 也全是 no-op stub（`bios.c:607-608`），认领成 no-op 会违背红线 3 的「未实现必须可见」；
> `0x2A` 的 36 项函数表 GBATEK 零记载 ⇒ BLOCKED；`0x26` HardReset 结构障碍维持 ⇒ 挂起。
> ⇒ **门禁终读数（2026-11-12）**：GBA 根 crate **299 passed / 0 failed / 20 ignored**（提交口径 ignored = 19 测量工具，
> **复现器清零、`REPRODUCERS = []`**）；vendor **249**（242 + 5 单元锁）；debug 93 / media 52 / formats 153 全绿；
> 两态 `cargo check` EXIT=0；`ctest -LE perf` **36/36**。夹具集合 **12 → 14 条**（新 `fixtures/lcd.rs` 注册进 G2，
> 守卫扫描模块 4 → 5）。⚠️ **实施期新坑两条**：① **探针观测不得用 `bus.read_half_word`**——它加 `cycles_count`
> （`bus.rs:673/1302`），轮询探针给机器**加速时钟并改变行为**（§1.2.3 的旧读数即出自此类探针）⇒ 探针观测一律
> `read_raw`；② **bus 字写会把未对齐地址向下对齐再写 4 字节** ⇒ 夹具逐字节 word 写每 4 字节只落 1 个
> （曾致 mode4 夹具假红），造数据要么按对齐字拼、要么用字节/半字写。
>
> ✅ **S4 · FC 侧修复批次已落地（2026-11-10，v2.0.3 r9）**：GitHub issue #12 的两个 NES 侧
> 缺陷（iNES loader 硬拒非 2 幂 PRG / mapper 191、199 未注册灰屏）**均已修复**——
> ① loader 的 PRG 切片 / 文件边界检查 / hash 改用 **raw** 字节数（**分配与映射仍用舍入后的
> 2 幂尺寸**，`SetupCartPRGMapping` 的要求）；② 191/199 进 `MapperEntry` 注册表。
> ⚠️ **199 不能套一行式基类**：v1.15 B.1 把 MMC3 变体的 power 统一成基类的
> `GenMMC3Power()`，而 199 有自己的 `M199Power`（DBZ 扩展寄存器 + `0x8001` 写处理器）
> ⇒ `Mapper199Cart` 覆写 `on_power()`。
> ⚠️ **同因的既有问题未修（单独立项）**：已注册的 **17 个带自定义 power 的 MMC3 变体**
> （12/37/44/45/47/49/52/114/115/165/195/205/245/249/250/254/406）**同样只跑
> `GenMMC3Power()`**，它们自己的 `MxxPower` 从不执行 ⇒ 与 199 同因，本轮未动。
> 文件域（`fceux11-formats` / `ines_load.cpp` / `boards/` / `tests/f11qa`）与 GBA 线零交集；
> NES 零回归门禁对 S4 **加倍适用**。⚠️ **`fceux11-formats` 此前不在任何门禁里**
> （纪律 10 活例）——`cargo test -p fceux11-formats --lib`
> **151 项**已实测并登记进门禁节，动该 crate 必跑。
> ⚠️ **S4 未做的两项**：B4 的人工步骤**已做**（r10：业主用 9 张 NES 卡带实测 v2.0.2_hotfix1
> + 上游 FCEUX 2.6.6 / 2.7.0 同参数对照）；F11QA 矩阵 `pass_to_fail=0` / grade ≥ B
> **已于 2026-11-12 由 CI 复核通过**（`main` 发布提交 `45fec33` 上 CI #320 / F11QA #95 全绿）。

> ⚠️ **不变式 1 的判据是 F11QA 矩阵 `108P/12F`**，本机跑的是它的**本地近似**
> `ctest`。**本地确定性门禁 = `ctest -LE perf`（**71 项**，须全绿；计数随新增测试增长，
> 以 `ctest -N -LE perf` 的 `Total Tests` 为准）**（**2026-12-23 外部 MMC3 计划 P0 起为 71 项**：
> 70 + `mapper_extmmc3_fingerprint_test`（外部 MMC3 族 **32 板冻结指纹，363/0**——P1 起三板改走
> Rust 后同一夹具即 parity 断言）；**2026-12-21 MMC3 v2.1.4 收口起曾为 70 项**：
> 67 + 3 项：`mapper_p1_framework_test`（P1 框架 58/0）· `mapper_mmc3_p2_test`（P2 试点三板 40/0）·
> `mapper_mmc3_p3_test`（P3/P4 全族 73/0）；
> **2026-12-17 addrlatch v2.1.3 收口起曾为 67 项**：
> 61 + 6 项：`mapper_reset_phase_test`（Reset 相位 FFI）· `mapper_handler_table_test`（handler id
> 16–21 表锁）· `mapper_dipswitch_state_test`（DIPSW 存档块）· `mapper_op_setchrmapping_test`（第 15 个
> op kind）· `mapper_addrlatch_golden_test`（A 类 5 板金标 40/0）· `mapper_addrlatch_fingerprint_test`
> （B/C 18 板 legacy 行为指纹 217/0）；
> **2026-12-12 起曾为 61 项**：60 +
> `unif_load_test`（**仓内第一个 `.unf` 夹具** · 14 条：标准容器装载 · `PRG0` 到达 `$8000` ·
> `CHR0` 不被 CHR-RAM 覆盖 · UNROM 板拿到**自己的** cart（17 字节状态体）且 latch 窗口能切 bank ·
> 无 MAPR 装载不凭空造 mapper-0 cart）——UNIF 装载器专项 P1/P3，变异体 U1/U2/U3 闭合、
> **U4（N1 悬空指针）不红 ⇒ 如实登记无确定性锚**；
> mapper 框架化 P3-0 前置 A 起为 60 项：59 + `mapper_op_setchr8r_test`（第 14 个 op kind
> `setchr8r` —— 该 kind 目前**无板使用**，故直接驱动执行器：bank 跟随 `b` · chip 跟随 `aux` ·
> 未知 kind 仍硬错误）；
> mapper P2 起为 59 项：58 + `mapper_init_failure_test`（失败语义：注入失败 ⇒ 装载必须失败 ·
> 下一次装载必须成功（R23）——`FCEUX11_TEST_MAPPER_INIT_FAIL` 每板每进程触发一次）；
> v2.1.1 起为 58 项（mapper 0 指纹 / datalatch 指纹 / phase lock 等）；
> **v2.0.9 起曾为 55 项**：54 +
> `crash_once_test`（崩溃报告一次性化：terminate / abort / SEH 三条路径各须
> **恰好 1 个非空 dump + 1 行摘要**；同秒两次 `write_crash_dump` 须产出**两个不同名**
> 的转储——三条变异体逐条实测可红）；
> v2.0.8 批 3 收口起为 54 项：52 +
> `log_sink_test`（日志 sink：路径推导 / 并发写 / 轮转 / 开关，26 腿）+
> `diagnostics_report_test`（诊断报告组装，12 腿）——两项均带**双向变异验证**；
> v2.0.8 批 2 收口起为 52 项：49 +
> `sram_flush_test`（电池存档周期落盘的分发语义）+ `sram_flush_tick_test`（周期决策）
> + `crash_dump_test`（本地 minidump 崩溃报告）——三项均带**双向变异验证**；
> v2.0.5 音视频线收口起为 49 项：47（A1 与
> 阶段 2 之后）+ 本阶段 audio_driver_fallback_test（A3）+ gba_throttle_reset_guard_test（GBA 节流复位守卫）；
> r15 起曾为 41 项：新增
> `lua_runner_rejects_failed_script`（脚本带 Lua 错误 ⇒ runner 必须非零退出）与
> `lua_runner_rejects_incomplete_script`（yield 永不结束 + 无 ROM ⇒ 模拟首轮失败 ⇒
> runner 必须非零退出）—— 两把 **WILL_FAIL** 回归锁，锁住「Lua runner 不得把
> 「脚本没跑完 / 带 Lua 错误」判成 PASS」这条诚实性；后者是 kgmqa-123 那个洞的
> **变异体**：还原 runner 改动即转红）；
> `bench_tolerance_test` 是 **advisory**（r55：full_frame 在本机随时钟上下文
> 漂移 +23% —— 同一构建热采 132.9 / 套件内 ~145 / 套件后 ~163 ms，2.5/5/10%
> 容差都实测假红过；基线随全量重链重采，读数只用来追大幅持续回退，历史真回归
> 量级是 +100%）。跑 ctest 时仍不要与构建/测试任务并行（并行会污染测量，r54 ②）。
> ⚠️ **ctest 的 PATH 注入已改为覆盖全部测试**（v2.0.8 r9）：此前是手工名单，
> 新测试漏项 ⇒ CI 上 exe 缺 `SDL2.dll`/`Qt6*.dll` ⇒ **Windows 加载器弹框**
> ⇒ 无桌面 runner 永久阻塞（**静默挂死 1500 s 且零输出**，本地因 POSIX
> loader 报错退出而假绿）。**新增测试不必再手工登记名单**，但仍须确认
> `ctest --show-only=json-v1` 里它的 `ENVIRONMENT_MODIFICATION` 在列。
>
> ⚠️ **GBA 的「画面与声音是否真的对」无法穷尽验证。** 现有资产是 MKSC 与 SMA4
> 两张商业卡带（S4 已用于实测）；差分参照 mGBA 0.10.5 在 `Research_only/`
> （gitignored，只做研究、不进构建）。已验到的是「接线自洽 + 守卫仍成立 +
> NES 未回归」。**`.srm` 跨模拟器字节级互通**同理未验 —— GA 门禁第 4 条已由
> r54（**用户裁决 2026-10-03：接受 GBA 模块不完美**）解除，验证转 S4 长尾；
> **GBA 长期 Alpha，不阻塞本体发版。**

v2.0 对 vendor 树的本地修改是 **34 处、跨 8 个源文件**（文件清单用
`git log --name-only --diff-filter=M -- src/rust/crates/gba-core/src/` 实测得出，
不是手数；`Cargo.toml` 不算源改动；r56 增 1 处，
v2.0.1 P0 增 1 处、P2 先行工作项增 1 处、r5 增 2 处、r12 计费修复增 1 处、
r17 定时器分频增 1 处、r21/r22 定时器两项增 2 处、r34 预取命中判据增 1 处、r36 DMA 逐单元排水与起始延迟增 1 处、
v2.0.3 r17 增 5 处（internal_memory.rs 4 + layer_2.rs 1）；
2026-11-21 OBJ 越界修复增 1 处（layer_obj.rs 窗口别名助手）；
被回退的 #24（r17）与 #27（r29 DMA 计数）保留编号但不计数）：

| 文件 | 处数 | 内容 |
|---|---|---|
| `src/cpu/arm7tdmi.rs` | 13 | S0' 接线 5 处 + S1a-1 的 halt 机制 4 处 + r56 的唤醒 IRQ 返回地址 1 处（**改变行为**，见 ATTRIBUTION §3.2.2）+ v2.0.1 P0 的 ARM SWI 编号位 1 处（**改变行为**，见 ATTRIBUTION §3.2.3）+ r5 的 LDRH/LDRSH 半字载入宽度 2 条（**仅测试**，见 §3.2.5） |
| `src/bus.rs` | 4 | v2.0.1 P2 先行工作项：**只有测试**（AGS 老化卡的 WAIT 类期望值，28 项），未动任何生产代码 —— 见 ATTRIBUTION §3.2.4；r12 的**取指/执行体 S 周期双计费修复**（**改变每一条指令的代价**，见 §3.2.6）；r34 的**预取命中判据改用 `last_opcode_fetch`**（**改变预取开启时 ROM 取指的计价**，AGS PREFETCH 两档 24/51 精确，见 §3.2.10）；r36 的 **DMA 块逐单元排水定时器 + 3 周期起始延迟**（**改变 DMA 代价并让定时器在块内走动**，AGS MEMORY 五项转绿，见 §3.2.11） |
| `src/cpu/hardware/timers.rs` | 3 | r17 的**定时器分频取错寄存器**（读 `TMxCNT_H` ⇒ 恒为 ÷1）修复 + r21/r22 的 TM0 cascade 位与使能启动延迟（**改变行为**）—— 见 ATTRIBUTION §3.2.7/§3.2.8 |
| `src/cpu/hardware/rtc.rs` | 3 | S2-b3：固定时刻覆盖（**不改变上游行为**） |
| `src/cpu/hardware/internal_memory.rs` | 8 | S2-b3 的 `rtc()` / `rtc_mut()` 2 处 + S3-1 的 `backup_type()` / `set_backup_type()` 2 处 + v2.0.3 r17 的 **EEPROM D1 动态容量 3 处**（`buffer_size` 0x0200 / `ensure_eeprom_capacity` / `load_battery` 旧档迁移，**改变行为**：`.srm` 从恒 32 KB 变 512 B 起步懒扩 8 KB）+ **`try_read_word` 越界臂半字对快路径** 1 处（契约/性能，总线值不变）——见 ATTRIBUTION §3.2.13–§3.2.16 |
| `src/cpu/hardware/lcd/object_attributes.rs` | 1 | v2.0.3 S2-a（r7）：OAM 禁止值（attr0 shape=3 / gfx mode=3）映射为 `ObjMode::Disabled`（**改变行为**：原每扫描线 panic ⇒ 闪退根因；现为真机语义「精灵不显示」）——见 ATTRIBUTION §3.2.12；⚠️ 重新 vendor 时新版上游大概率仍是 panic，**合并会静默把闪退带回来** |
| `src/cpu/hardware/lcd/layers/layer_2.rs` | 1 | v2.0.3 S3-e（r17）：**mode 5 页面翻转**（`render_mode5` 补 `frame_offset = bit4 ? 0xA000 : 0`，与 mode 4 同式；**改变行为**：此前 mode 5 恒读第 0 页）——见 ATTRIBUTION §3.2.17；⚠️ GBATEK `:3198` 证实 mode 4 的 index 0 透明是**正确**行为，别当缺陷改（有防回归锁） |
| `src/cpu/hardware/lcd/layers/layer_obj.rs` | 1 | 2026-11-21（OBJ 越界修复）：**OBJ 瓦片读取的窗口别名助手**——四处直索引（渲染 8bpp/4bpp + OBJ 窗口掩码 8bpp/4bpp）收敛到 `obj_tile_data`（越窗回绕 `& 0x7FFF`，gbadoc 镜像语义；**改变行为**：原越窗直索引 panic ⇒ release 杀进程，实证 0004/0015 两卡开卡即死）——见 ATTRIBUTION §3.2.18；⚠️ 重新 vendor 时上游仍是直索引 panic，**合并会静默把「大批精灵跨窗游戏开卡即死」带回来**，与 §3.2.12/§3.2.3 同级第一核对项 |

**后三个文件里的改动都不改变「不覆盖时的行为」。** 但**补丁集已不再是「集中在一个
文件」**（r38 ④ / r46 ①）—— 改动前先确认这一点是否仍成立，`rtc.rs`、
`internal_memory.rs`、`bus.rs` 都要查。重新 vendor 时看 `ATTRIBUTION.md` §3.2 与
§3.2.1–§3.2.7、§3.5。

> ⚠️ **§3.2.3 那一处与上面 17 处性质不同：上游是错的，不是不完整。** 重新 vendor
> 时新版上游很可能仍读低字节，**合并会把修复悄悄覆盖回去且无人报警**，所以它是
> 重新 vendor 要**第一个**核对的项。另外它也是唯一一处「删掉它本仓库测试也发现不了」
> 的补丁 —— `gate.rs` 与 `swi/mod.rs` 的 ARM SWI 编码器当时与缺陷同错，两处已随本
> 次修复改正。

## 长尾（r57 收口后按需驱动——没有待办的主动清单）

> ⚠️ **2026-11-15 起部分长尾已进入 v2.0.5 的排期**：见
> `docs/history/plans/FCEUX11-v2.0.5_构建计划.md` §二 2.2（纳入 LT-03 / LT-04 / LT-08 /
> LT-09 / LT-10 / LT-16 / LT-17 共 7 条，另有 10 条按业主筛选口径排除）。
> **本节其余条目仍按需驱动**，且 **v2.0.5 的工作分支尚未建立**（分支动作须业主逐次明确指示）。

v2.0 GBA 计划建设期已收口归档（r57 用户裁决）。剩余长尾全部**按需驱动**，
每项带触发条件；启动时以独立小任务立项，结果记 CHANGELOG 与本文件：

1. **RTC C++ 接线**（挂起）：`gba_rtc_set_time` / `gba_rtc_time` 两个导出在
   `frame.rs`，C++ 侧**零调用**。默认宿主时钟已让 RTC 游戏正常跑；接线只服务
   「钉时刻/调试」。触发条件：出现需要调时间的真实用例。接线前先想清楚凭什么
   判断卡带带 RTC（r38 刻意未导出该信息，防给非 RTC 卡带开假开关）。
2. **存档类型手动覆盖 UI**（挂起）：`gba_set_save_type` 有导出、无 UI。「类型
   不明时拒绝写入」核心侧已强制；UI 侧属产品决定。触发条件：某游戏存档类型
   误判。
3. **S4 兼容性**（报告驱动）：MKSC（r56 修复，用户已确认可运行）与 SMA4 已验
   主路径；其余游戏跑不动再立项排查。**先例教训**：r53、r56 两轮系统性缺陷
   均由真卡带发现、锁测试全绿——新的兼容性报告按 r53/r56 的探针+差分方法处理。
   **同族第三例已发生**：v2.0.1 P0 的 ARM SWI 编号缺陷同样在 246 项锁测试全绿的
   状态下存在（测试自己的编码器与缺陷同错），靠外部参照才暴露。**推论：新增
   门禁时先问「这条断言的通过原因，与它要验的那条路径是不是同一条」**——
   r33 记过一次、v2.0.1 P0 又记一次，两次都是「测试与实现同错，闭环自洽」。
4. **DMA 两项时序 RE**（报告驱动，v2.0.1 归档后移交）：`DMA DISPLAY START`
   （timing=3 触发未实现）与 `DMA PRIORITY`（通道仲裁）各需自己的 RE；
   方法与常数出处见归档计划 `docs/history/plans/FCEUX11-v2.0.1_GBAEUX11精度优化计划.md`。
   另有唯一取证待办：`start_delay = 2` 目前仍是以 AGS 为准绳的标定值，需要
   独立于 AGS 的来源（GBATEK TMxCNT_H 写入时序说明或第二套参照实现）。
5. **§9.1 八条开放限制**（L1/L2/L4/L6/L7/L10/L13/L15）：r42/r54 裁决 Alpha
   阶段长期开放，无需工作；全文见归档计划 §9.1。
6. **FireRed 的 init 时序竞争**（报告驱动，v2.0.3 r16 移交）：忙等轮询
   IWRAM `0x0300310C`（gMain+0x1C）的 bit0，写入方 = VBlank IRQ 回调
   （ROM `0x080007B4`）——但游戏自身的 IRQ 管理器把意图写进影子
   （`0x03000004=0x0008`）后「影子→硬件」apply 从未运行（DISPSTAT bit3 未开闸）；
   加速时钟 +25% 对照跑里 apply 执行、游戏活 ⇒ init 时序竞争，属 **GBA 精度范畴**
   （本轮范围外）。入口线索：`0x030000C0` 锁 + `0x03000060` 队列 + flusher
   `0x08000A18` 的调用方。取证读数：`docs/history/plans/FCEUX11-v2.0.3_GBA卡带兼容性优化计划.md`
   §1.2.3 的 r16 收口注。**✅ r19：已知一个确定性「解楔」**——r17 落地的 `0x01`
   RegisterRamReset 强制空白（GBATEK `:193540-193541`）使 FireRed 在标准 240 帧
   探针窗口越过竞争（双向变异定位实证）；竞态本身未修，若未来要治本按入口线索立项。
7. **ROM 开放总线的 mGBA 两例外**（报告驱动，r17 未跟）：mGBA 0.10.5 对
   **1 MiB 卡的 4 倍镜像**与**非 2 幂 ROM（烧录卡）的补零**有额外行为，本仓一律
   开放总线公式；现有夹具对 1 MiB 类卡不设防。触发条件：出现实际受影响的卡带
   或差分证据。
8. **MKSC 取证长尾（2026-11-21 收口，报告驱动）**：W3 存档端到端的**触发侧**降级
   为业主 GUI 人工（设置屏 SELECT 入口条件是游戏 UI 谜题——游戏活表完整看到按键
   却不响应；比赛记录需真实驾驶），**观测侧工具已就绪**（研究区
   `Research_only/mksc_study/` 的 harness：电池哈希监视 + `.srm` 快照 + DMA/按键
   监视）。触发条件：业主人工触发一次存档后，跑 `.srm` 前后对照与重载读回即可
   闭环。SELECT 谜题若在 GUI 上复现（设置屏打不开）→ 另立 RE。方法论裁定
   （通用机制主线 / 不做逐卡 hack）见归档计划 §〇，约束所有后续 GBA 兼容性工作。
   根 crate 测试现 **326 总**（306 passed + 20 ignored，含 2026-11-21 OBJ 窗口跨度的 4 条新锁）。
   ⚠️ **GUI 每帧路径此前零覆盖**：帧拉取（`gba_frame_buffer`）只在 GUI 跑，全部
   无头探针直连 `Gba::step` 从不经过——bit15 帧缓冲崩溃（59f95c3 修复）恰好只
   在那条路径上。研究区 harness 新增 **FFI 模式**（`MKSC_FFI=1`，复刻 GUI 帧序列
   且帧哈希可观测）：任何「GUI 冻结但探针全绿」的报告，先跑 FFI 模式再下结论。

## v2.0.2 线（NES 侧）的收口状态（2026-11-08，r26）

> 发版主线文档已重组为两份：**已完成**项的事实源是
> `docs/history/plans/FCEUX11-v2.0.2_DEBUG与性能优化-已完成项归档.md`（收口于 **r26**，
> 含当时实跑的 ctest / cargo / 矩阵读数），**未完成**项是
> `docs/history/plans/FCEUX11-v2.0.2_残留精度与调试待办-review报告.md`。
> 本节只记**下一任接手的人会踩到的**东西。

1. **A6/D5-S3-S5 已关闭（业主裁决 r25）** —— bus 直读快路径**不再立项**。理由三条：
   探针三连稳定但收益 3–8% 骑线；r12 排它后面的「D1 收口后再动」前提在方法论上
   不成立（收益是性能问题，静默探针测不出）；两个更便宜替代（**PGO** 开关现成 /
   **A7**）从未动。S0+S2 的 85 条护甲断言**转常驻**、零维持成本。
   ⇒ **A6 已关闭，不要照着旧计划立项**；替代槽位是 PGO（从未评估）或 A7（未动工），
   两者的状态见 review 报告 §1.3 / §1.11。
2. **F-2 已修（r26，`ce89bc7`）** —— 无头回落反汇编器
   （`src/rust/crates/fceux11-debug/src/asm.rs`）的助记符表原按列书写，**整个 zp
   列解码为 ORA**、0x8D/0x8E/0x8C/0x91/0x99/0x9D 落 `???`。现为按 opcode 升序的
   官方 6502 全集（151）+ 6 条单字节 NOP，锁测试 `lock_disasm_mnemonics_256`
   （256 项穷举、**扁平独立参照表**）。只污染 `FCEUX11_TRACE` 无头 trace 文本，
   Qt 调试器走独立实现不受影响。
   **⚠️ 它的端到端验证脚本在 `.zcode/d1s2/a1_checklist/verify_trace_f2.py`** ——
   按 ROM 字节推导期望值逐行比对官方矩阵，比单元锁多走一段真实链路
   （`trace_common.cpp:33` → `asm.cpp:24` → Rust → 文本）。
3. **两个 crate 的 Rust 锁测试曾不在任何门禁里** —— `cargo test -p fceux11-rust`
   **不跑依赖 crate 的测试**（`fceux11-debug` 93 项 / `fceux11-media` 52 项），
   且 **CI 里没有任何 cargo 环节**。⇒ F-2 的锁与 A5 G3 的绝对金标准向量锁
   （`lock_resample_interpolation_golden_vector`）**写了却一次都没跑过**。
   本轮已把两条命令补进「门禁」节。**新增锁测试时必须确认它落在哪条命令的路径上。**
4. **业主四项裁决（2026-11-08，收口前）**：D1 round-2 两项章程（(C) DMC 计费界定 /
   VBL 锚 K 扫参）**转长尾**；F-1（Lua `emu.frameadvance()` abort）**转长尾**；
   §八 出口判据的 107 条**改写**为「协议缺陷已修、端到端按 defer 记已知限制」；
   **不打 tag**（版本口径与 CHANGELOG 对齐即可，push/tag 另需明示）。
   ⇒ **int_4 / 037 / 050 / 107 在 `tests/tests.json` 里全是 `failure_means: advisory`
   且基线为 `false`** ⇒ 修它们**不改 grade、不改 pass_to_fail**，判红体系上零收益。
   这是「收益不大就不做」这条裁决的**硬依据**，下次评估精度项前先查这一列。

## v2.0.2_hotfix1 发版（2026-11-10）

> **v2.0.3 线尚未收口，但本体先发一个 hotfix**：业主裁决「S4 收尾 + GBA 侧在途工作
> 不影响 GBA 正常功能 ⇒ 可正常发布」。发版内容 = **v2.0.2 全部成果** +
> **S4 · FC 侧修复批次**（GitHub issue #12）+ GBA 侧 S1-a/S1-b/S2-a 的在途成果。

1. **版本口径**：`src/version.h` 的 `FCEU_HOTFIX_TAG` = `"_hotfix1"`，
   `FCEU_DISPLAY_VERSION` = `v2.0.2_hotfix1`。⚠️ **数值口径不动**
   （`FCEU_VERSION_NUMERIC` 仍 `20202`、`FCEU_VERSION_TWEAK` 不参与计算）——
   那个数进 FCSX 电影模式存档头（`state.cpp:397`）与录像头（`movie_record.cpp:591`），
   改了会让 v2.0.2 的存档/录像与本版**互读失败**。
   ⚠️ `CMakeLists.txt` 的 `project(FCEUX11 VERSION 2.0.2)` **故意不动** ——
   CMake 的 `VERSION` 只吃数字段，装不下 `_hotfix1` 后缀。
2. **本次发版对 GBA 侧的影响面**（v2.0.3 未完成部分是否影响正常功能）：
   ① S1-a 的夹具与守卫全在 `#[cfg(test)]` ⇒ **发布版零开销**；② S1-b 的探针改造
   （SWI 陷阱记录 / panic 捕获 / 输入注入）里**记数与注入器是 `#[cfg(test)]`**，
   生产路径只多了一层 `catch_unwind` 包装 —— release 是 `panic = "abort"`，
   **catch 不可能触发，行为与改前逐字相同**；③ S2-a 是**行为变更**（OAM 禁止值
   ⇒ 精灵禁用），它修的正是闪退根因 ⇒ 严格改善。
   ⇒ **结论：GBA 侧在途工作不改变 GBA 正常功能。**
3. **发版时随包登记的已知限制**（CHANGELOG `[2.0.3]` 段的 Known limitations 同款）：
   GBA 仍是 Alpha（SWI 声音家族 12 号 + `0x2A` 维持兜底、EEPROM 型号不建模但已走动态容量、
   GPIO/RTC 未做）· **4 张失败卡带仅 FireRed 经人工复核确认兼容，其余 3 张仍未确认**
   （机器判据全过 ≠ 兼容）· **17 个带自定义 power 的 MMC3 变体与 199 同因但未修**
   （只修了 198 与 199）· F11QA 矩阵**已于 2026-11-12 由 CI 复核通过**。
4. ⚠️ **发版不等于打 tag**：本地 `add`+`commit` 照做，**push / tag / 建分支一律等
   业主明确指示**。

> **🔴 2026-11-10 追加（S4 的 B4 人工步骤 + 上游对照实验的结果）**：业主用 9 张 NES 卡带
> 实测 v2.0.2_hotfix1，并与**上游 FCEUX 2.6.6 / 2.7.0** 做了同参数对照（抓模拟器窗口取
> 画面区像素统计）。结论：**S4 的两个修复都真实生效**（registry 让 3 张 191/199 卡能出画面；
> loader 让非 2 幂 PRG 卡从「被拒」变成「能装载」），**9 张里 8 张与上游行为一致**；
> **唯一不同的一张（吞食天地2）暴露了两个本仓真实缺陷**：
> ① **hash 作用域**——本仓按 **raw PRG** 算 CRC32/MD5，上游与 `src/ines-correct.h` 修正表
> 都按**舍入 + 0xFF 填充**后的缓冲区算 ⇒ 非 2 幂 PRG 的 ROM 必然查不中修正表
> （吞食天地2 的 raw CRC `0x50D82653` 查不到、padded CRC `0x28192599` 命中
> `{0x28192599, 198, -1}` —— **它实际是 mapper 198，不是头里的 4**）；
> ② **修正写回缺失**——`src/ines_load.cpp` 的 `ines_apply_corrections()` 把修正后的 mapper
> 写进**局部** `parseResult.mapper_no`，`tofix & 1` 分支是**空注释** ⇒ **整张 251 条修正表的
> mapper 修正在本仓整体失效**（镜像/电池/清 VROM 三类修正是写回了的）。
> ⇒ **S5 已落地**（计划 §四之三）：A1 hash 作用域改回 padded（**推翻 S4 的 A3 决策**——它漏了
> hash 同时是修正表的查找键）、A2 mapper 修正写回、A3 mapper 198 跑自己的 `M195Power`
> （否则 $5000 没有工作 RAM）、A4/A5 四条锁（formats **151 → 153**）。
> ⇒ **验证**：吞食天地2 **跑出与上游一致的游戏标题画面**；9 张里 **8 张与上游逐字一致**，
> 剩下 4 张（Q Boy / SD高达外传2 / SD高达外传3 两版）**双方都灰屏** ⇒ 上游级缺口，非本仓回归。
> 门禁：`ctest -LE perf` **36/36**；GBA 根 266/24、vendor 242、debug 93、media 52、formats 153 全绿。
> ⚠️ **口径更正**：本仓 fork 的上游基线是 **FCEUX 2.6.6**（`1c35642:src/version.h`），
> **「1.15」是本项目自己的版本线**——别再混。
> ⚠️ **本仓 exe 不吃命令行 ROM**（Qt 前端从不调 `Config::_parseArgs`）⇒ 自动化测试必须走
> GUI（Alt+F→O→**剪贴板粘贴**路径→Enter；中文路径无法用 SendKeys 直输）。

## S3-3 实施时踩到的三件事（给下一个接手的人）

1. **`FCEUSS_Save` / `FCEUSS_Load` 是所有即时存档入口的唯一收敛点**：10 个槽位、
   Save/Load State As、F8/F9（`ConsoleFile.cpp:389,399`）、热键
   （`src/input.cpp:1065,1082`）全部汇到这两个函数。分支插在「文件已开、序列化器
   未到」之间，文件名生成、备份拷贝、undo 记账、槽位标记**全部复用**，菜单因此
   免费获得。
2. **菜单门控此前是灰的，原因是结构性的**：`FCEU_IsValidUI` 判 `!GameInfo`，而
   `.gba` 装载时 `ResetGameLoaded()` → `FCEU_CloseGame()` 已把 `GameInfo` 置空
   （`fceu.cpp:201-202`），`GbaLoad` 从不构造它。必须拆组放行 savestate 六项，
   **录像三项与 `VIEWSLOTS` 保持 `GameInfo` 判据**（不变式 9 红线：录像须显式
   声明不可用）。
3. **一个我查到底后自己证伪的推断**：我以为 `FileBase` 会残留上一局 NES 的值，
   导致 GBA 存档覆盖别人的存档位。**不成立** —— `GetFileBase()` 在
   `fceu.cpp:459` 对每个文件（含 `.gba`）都调用。记在这里是因为它看起来非常可信，
   而「看起来可信」正是这类缺陷的特征。

## 代码地图

```
src/rust/src/gba/            一手 GBA 逻辑（根 crate 的模块，不是独立 crate）
  mod.rs                     接线：install_swi_hook
  bios.rs                    stub BIOS，16 KB 镜像由 const fn 逐字写入
  ffi.rs                     C ABI 探针面（6 个符号）+ 两个漂移守卫
  frame.rs                   生命周期 / 帧缓冲 / 水印 / 输入 / savestate / RTC / 电池存档的导出面
  audio.rs                   分数采样时钟 + 转换链 + 5 个符号
  overlay.rs                 帧尺寸常量 + 水印旗标（v2.0.7 起画面不再绘制 BETA 标，旗标/ABI 保留）
  gate.rs                    真实 ARM 指令流的自建门禁
  save.rs                    savestate 编解码（serde_json + 指纹 + 侧车 + 工作线程）
  rtc.rs                     RTC 固定时刻覆盖 + 芯片级端到端测试
  decoupling.rs              四条解耦守卫 + 两条自检（含 S3-3 的 state.cpp 位置守卫）
  swi/…                      dispatch 与各 SWI 的实现
src/gba_load.{h,cpp}         C++ 侧唯一的 GBA C ABI 调用点：装载器 + 会话状态 + 每帧步进 + 帧缓冲 + `.srm` / savestate 文件
src/state.cpp                即时存档：仅 `FCEUSS_Save` / `FCEUSS_Load` 两处分支（唯一收敛点）
src/drivers/Qt/ConsoleViewerSDL.{h,cpp}   GBA 的呈现分支（NES 那一侧逐字不动）
src/drivers/Qt/fceuWrapper.cpp            每帧分支 + 限速/音量/音频排空
src/rust/crates/gba-core/    vendor 的 GBA 硬件核心（clementine, MIT）
src/rust/crates/fceux11-mapper/  mapper core（**零依赖叶子 crate**）：mapper 0（NROM）与 datalatch 族（2/3/7/13）已全量迁入
                             （2026-12-12 框架化 P1 ② 起按目标架构重组：新增 core/ + boards/，ffi_latch.rs 已删）
  plan.rs                    **14** 个冻结 op 编号（1..13 + P3-0 前置 A 的 `SetChr8r = 14`）+ 定长 `Plan`
                             （满则拒绝，不截断）；常量经 build.rs 手工块进生成头
  core/mod.rs                板无关核心：统一 `MapperSpec`（32 B）/ 唯一 `MapperError`(-1..-4) / 两族投影
  boards/nrom.rs             mapper 0 状态机：spec 校验、WRAM 所有权、power 8 条 op、16 字节快照
  boards/latch/mod.rs        datalatch 共享核心（纯算法、无全局状态）：latche / bus conflict / 17 字节状态体
                             骨架 / WRAM 与 iNES2 规则 / **board profile（写窗口 `write_window()` · 初值
                             `latch_init()`）**
  boards/latch/{uxrom,cnrom,axrom,cprom}.rs   四个独立板模块（各自 profile + sync + 状态体三字节）
  state.rs                   mapper 状态体编解码（短缓冲不写，避免与短金标假性相等）
  ffi.rs                     **唯一一套** 8 个 `extern "C"`（probe/create/begin/power/write/resync/
                             snapshot/close，板在 create 时按 `spec.board` 解析一次）；自检空指针、
                             返回错误码、**不 panic**；NROM 的 begin/resync = **空 plan**
src/mapper_rust_exec.{h,cpp} **唯一的计划执行器**（P1 ①）：13+1 个 op kind 的 switch + handler id 分派
                              （`Env` 参数化：tag / wram / 额外处理器表 / 失败标志与计数存储）
                              + **唯一**的共享 init 失败标志（P2：两个 loader 入口清零 ⇒ 修 R23）
src/mapper0_rust.{h,cpp}     mapper 0 的 C++ 侧：**唯一**的 fceux11_mapper_* 调用点（板 0）
                              （trampoline `NROM_Init` + `RustNromCart`；执行器在 mapper_rust_exec）
src/mapper_latch_rust.{h,cpp} datalatch 族的 C++ 侧：**唯一**的 fceux11_mapper_* 调用点（板 2/3/7/13）
                              （四个 `*_Init` trampoline + `RustLatchWrite` + `RustLatchCart`；无后端开关）
src/rust/build.rs            cbindgen → fceux11_rust.h（GBA 的 C ABI 是**手写**的；mapper 的 op / handler
                             常量块也是**手工追加**的 —— `extract_body` 会丢掉 cbindgen 的 `#define`）
```

> 根 crate 的 `Cargo.toml` 里有 `rtrb`、`serde`（带 `derive`）、`serde_json` 三个
> `{ optional = true }`：前两个是 `Gba::init_audio` / 派生宏要求**我们这侧**能命名这些
> 类型。全部挂在 `gba` feature 下，`--no-default-features` 时不进图（不变式 8）。

## 门禁（这台机器上跑得通的写法）

```powershell
$vc = "C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools\VC\Auxiliary\Build\vcvars64.bat"

# GBA 锁测试
cmd /c "call `"$vc`" >nul 2>&1 && cd /d D:\Project\FCEUX11\src\rust && cargo test -p fceux11-rust --no-default-features --features gba --lib"
# vendor 核心自己的单元测试（r17 后 **249** 项；此前 242 = 244 − 2 ignored）。**这一条以前不存在**：
# vendoring 丢了 [dev-dependencies]，pretty_assertions 缺失使 `cargo test -p gba-core`
# 根本编不过，而门禁只跑根 crate，于是这 242 项一直「不存在」而不是「失败」。
# bus.rs 的时序测试全在这里，P2 之后要在时序模型上动手，先把它跑起来。
cmd /c "call `"$vc`" >nul 2>&1 && cd /d D:\Project\FCEUX11\src\rust && cargo test -p gba-core --lib"
# **NES 侧两个 crate 的 Rust 锁测试（r26 补录）**：`cargo test -p fceux11-rust` **不跑
# 依赖 crate 的测试**（`fceux11-debug` / `fceux11-media` 是 path dependency，其
# `#[cfg(test)]` 模块在该命令下不参与编译）⇒ 这两条命令缺了，那 93 + 52 项
# **一次都不会跑**，且没有任何一层报警（A5 G3 的绝对金标准向量锁就在 media 里）。
cmd /c "call `"$vc`" >nul 2>&1 && cd /d D:\Project\FCEUX11\src\rust && cargo test -p fceux11-debug --lib"
cmd /c "call `"$vc`" >nul 2>&1 && cd /d D:\Project\FCEUX11\src\rust && cargo test -p fceux11-media"
# **FC loader/formats crate（r8 补录，2026-11-10）**：此前的门禁清单漏了它——
# `fceux11-formats` 的 150 项测试**一次都没被任何命令跑过**（纪律 10 的活例）。
# v2.0.3 S4（FC 侧修复批次）要动 iNES loader，这条是它的门禁；基线 **168 项全绿**
# （r9 加 1 条 S4 锁 + r11 加 2 条 S5 锁；r12 V20 再加 1 条 = 154；v2.0.8 批 2
# P2 原子写锁 +2 = 156/158 = **160/0**；**2026-12-12 UNIF 装载器专项 P1 加 8 条解析器单测
# ⇒ 168/0**，其中 4 条是 R21 的锚：标准 `PRG0`/`CHR0` 被识别 · 越界 chunk id 硬失败 ·
# index 15 合法 · MD5 计入 —— **该解析器此前零单测覆盖**）。
# ✅ **v2.0.9 起该 crate 的锁也在 CI 跑**（此前 CI 无 cargo 环节，见门禁节）。
cmd /c "call `"$vc`" >nul 2>&1 && cd /d D:\Project\FCEUX11\src\rust && cargo test -p fceux11-formats --lib"
# **mapper crate（2026-12-12 补录，2026-12-21 基线更新）**：此前**本地门禁清单里没有它**
# （纪律 10 又一例 —— CI 的 STEP1 有 `-p fceux11-mapper`，但本地清单漏了）⇒ 那 100+ 条锁只在 CI 跑。
# 基线 **177 项全绿**。数目链条（每一步都是实测）：`117`（r8 前/后复核读数）→ **P3 ① 删掉四个
# per-board 模块 `axrom.rs`/`cnrom.rs`/`cprom.rs`/`uxrom.rs` 连同它们自带的单测** ⇒ `102` →
# **+2 条 P3 映射锁** ⇒ **104** → **addrlatch P1–P3**（P1-b 108 / P1-d 114 / P2 126 / P3 127）→
# **P4 131/0**（+ G7/G10 守卫、read handler/227 CHR 保护/状态体 mirror 等新锁）→ **MMC3 P1 152 → P2 166 → P3/P4 177**
# （+ handler 27–54 / StateCells add_view / MMC3 全板状态机与 41 Init 单一拓扑守卫、G7 调用方 == 28 锁）；
# 另有 G1/G2（3 bridge）源码扫描锁与 G6/G10/G7 legacy 清零锁。
# ⚠️ 别再照 117/104/131 核对。动该 crate 必跑。
cmd /c "call `"$vc`" >nul 2>&1 && cd /d D:\Project\FCEUX11\src\rust && cargo test -p fceux11-mapper --lib"
# **utils crate（r8 补录）**：V24 的 5 条锁在此；基线 **51 项全绿**。
cmd /c "call `"$vc`" >nul 2>&1 && cd /d D:\Project\FCEUX11\src\rust && cargo test -p fceux11-utils --lib"
# **Lua 绑定 crate（r11 补录，2026-11-14）**：V25/V22 之前 `fceux11-lua` 的测试**不在任何门禁里**
# （纪律 10 又一例）；V25/V22 落地时基线 49 → **54 项全绿**（+5 锁 +4 迁移）。动该 crate 必跑。
cmd /c "call `"$vc`" >nul 2>&1 && cd /d D:\Project\FCEUX11\src\rust && cargo test -p fceux11-lua --lib"
# **v2.0.9 补录三个此前不在任何门禁里的 crate**（纪律 10 第三例，也是本次审计报告 P1 的
# 直接后果）：① `fceux11-core` **33 项**（savestate 序列化 sformat/state_file + 总线）
#   —— 它是根 crate 的依赖、每天都被编译，却**没有任何一条门禁命令跑过它的测试**；
#   ② `f11qa` **199 项**（184 lib + **15 项集成测试**：`crates/f11qa/tests/{config_store,
#   pixbuf_pool,state_facade}.rs`）—— 注意 `--lib` **不跑集成测试**，故这一条**不能加
#   `--lib`**；③ `fceux11-rom-tests` **2 项**（孤儿 workspace 成员，仓内无消费者）。
cmd /c "call `"$vc`" >nul 2>&1 && cd /d D:\Project\FCEUX11\src\rust && cargo test -p fceux11-core --lib"
cmd /c "call `"$vc`" >nul 2>&1 && cd /d D:\Project\FCEUX11\src\rust && cargo test -p f11qa"
cmd /c "call `"$vc`" >nul 2>&1 && cd /d D:\Project\FCEUX11\src\rust && cargo test -p fceux11-rom-tests"
# ⚠️ **v2.0.9：以上十条 Rust 门禁现在也在 CI 跑**（`.github/workflows/f11qa.yml` 的
# "Rust crate lock tests" 两步，job 末尾）。此前 CI **完全没有 cargo 环节** ⇒ 整个
# workspace 约 1197 项锁测试只在本地跑——这正是纪律 10 的活例（已记三次）。
# CI 侧用 **dev（默认）profile**。
# ⚠️ **不要改成 `--release`**：gba-core 有 4 条 `#[should_panic]` 断在
# `debug_assert!` 边界检查上（`crates/gba-core/src/bitwise.rs:18/25/32`、
# `cpu/arm7tdmi.rs:1933`）⇒ release profile 下 `debug_assertions` 关闭、根本不 panic
# ⇒ 那 4 条**恒红**（实测：release 245 passed/4 failed，dev 249/0）。
# ⚠️ **CI 侧用 `--all-targets`（本地侧不需要）**：CI 的那一步跑
# `cargo test --all-targets …`（单元 + 集成测试，**不含 doctest**）。原因：vendor 树
# gba-core 的 doc 示例是上游的，引用了 vendored 布局里不存在的 `emu::` 模块 ⇒
# `error[E0433]: cannot find module or crate 'emu'` ⇒ doctest 编不过 ⇒ exit 101。
# vendor 树不改 ⇒ CI 排除 doctest（这组 crate 里只有 gba-core 有 doc 示例，无覆盖损失）。
# ⚠️ **CI 的 Rust 步骤必须用默认 shell（pwsh），不要用 `shell: bash`**：`shell: bash`
# 会把 `C:\Program Files\Git\usr\bin` 放到 MSVC 的 bin 目录**前面**，而 Git 的
# `usr\bin\link.exe` 是 **MSYS 的 `ln`**（不是微软的链接器）⇒ cargo 按名字调
# `link.exe` ⇒ 每个带 build script 的 crate 链接失败：
# `note: /usr/bin/link: extra operand '…build_script_build…rcgu.o'` ⇒ exit 101。
# （本地已复现：把 Git 的 usr/bin 放在 PATH 前面即复现同一条错误。）
# 同族坑：`shutdown.exe` 被 MSYS 吞参数（见下方「坑 17」）。

# **许可证头门禁（v2.0.8 批 1 补录，2026-11-22）**：src/ 下所有 C/C++ 必须含 GPL 文本或在
# 白名单（第三方/生成文件）⇒ 期望 EXIT=0，红时逐文件点名。CI 在 Setup Python 之后同步执行
# （v2.0.9 起在 `f11qa.yml` 的 "License header check"；此前在已删除的 `ci.yml`）。
# 白名单登记表 =
# scripts/license_headers/third_party_whitelist.json（58 条，逐族依据见 COPYRIGHT_AUDIT.md §6.3）。
# ⚠️ 新增源文件没带头 → 本地与 CI 都红；**新 vendor 第三方代码必须登记进白名单，绝不盖章**。
python scripts/license_headers/check.py

# 两态 feature 检查（第二态同时复核不变式 8：关 feature 时 vendor 树退出编译图）
cmd /c "call `"$vc`" >nul 2>&1 && cd /d D:\Project\FCEUX11\src\rust && cargo check --workspace --no-default-features"
cmd /c "call `"$vc`" >nul 2>&1 && cd /d D:\Project\FCEUX11\src\rust && cargo check --workspace"

# 全量构建 + NES 零回归
cmd /c "call `"$vc`" >nul 2>&1 && cd /d D:\Project\FCEUX11 && cmake --build build --config Release
$env:PATH="D:\Project\FCEUX11\vcpkg_installed\x64-windows\bin;$env:PATH"
& "D:\Program Files\CMake\bin\ctest.exe" --test-dir D:\Project\FCEUX11\build -j 4
```

### v2.0.9 变更登记（第三方审计 V2 整改 + CI 收敛）

**崩溃报告器的契约变了**（`src/crash_handler.{h,cpp}`）：

1. **一次崩溃事件 = 一份转储 + 一行摘要**。一次性标志（`std::atomic<bool>` +
   `exchange`）下沉进 `report()`，覆盖全部路径且跨线程唯一；它在**写盘之前**置位 ⇒
   转储过程自身崩溃也不会递归。
2. **转储文件名绝不互相覆盖**：同名时追加 `_2` / `_3` …（`CREATE_NEW`）。
3. **`FCEUX11_CRASH_DIR` 环境变量**可强制转储目录（测试隔离 + 人工探针），优先级
   高于 base 目录 / exe 目录 / 临时目录。
4. **新增 pre-report hook**（`set_crash_pre_hook()`）：由 `report()` 在写盘前调用一次，
   是**所有崩溃路径共享的唯一入口**。驱动层用它把 `fceux_diag` 的符号化背迹挂上去。
   ⚠️ **为什么不能只串联 terminate handler**：实测路由表显示，装了 SEH filter 之后
   —— main 内逃逸的 C++ 异常（0xE06D7363）**根本不进 terminate**（SEH filter 抢在
   前面）；线程内逃逸的异常**直接走 SIGABRT**。⇒ 最常见的两条路径都不经过 terminate。

**CI 结构变了**（`.github/workflows/`）：

5. **`.github/workflows/ci.yml` 已删除**。它与 `f11qa.yml` 在 `main` 上各自做了一遍
   「configure → 全量构建（62 个测试 exe，Release 全开 LTCG）→ 同一条 `ctest -LE perf`」
   ⇒ 每次 push 付两次全量构建。它独有的检查（license header / blargg 缓存 / 5 个
   PR-only 漂移检查 / ROM Regression / bench ×2）已**移植**进 `f11qa.yml`。
6. **ctest 步换严格版**：f11qa 原来的那一步带 `continue-on-error: true`
   （**吞掉所有失败**）⇒ 现在失败即 job 失败，并保留 step summary 镜像 +
   `::error::FAILED-TEST` 注解（无 admin 权限也能诊断）。
7. **Rust 锁测试进 CI**：job 末尾两步 `cargo test`（10 个 crate，约 1197 项），用
   **dev（默认）profile**（与本地门禁逐字一致）。⚠️ **不要用 `--release`**：gba-core
   有 4 条 `#[should_panic]` 断在 `debug_assert!` 上 ⇒ release 下恒红（实测
   245/4 failed vs dev 249/0）。
8. ⚠️ **发布门禁同步改了**：`scripts/check_release_gates.py` 原本要求「本次提交有一个
   **CI** workflow 的绿 run」⇒ 删掉 ci.yml 后**永远不会有** ⇒ 每次发版都会卡到超时。
   ⇒ 改为只等 F11QA（`BUILD_TEST_WORKFLOWS` 列表），`release.yml` 的 job/step 名同步。
9. **顺带修了一处缓存失效**：`Cache Rust` 缓存的是 `src/rust/target`，而 CMake 的
   cargo 构建用的是 `build/src/rust/target`（`src/rust/CMakeLists.txt:34`）⇒ 缓存从未
   覆盖到它 ⇒ 每次 CI 从零重编整个 Rust 依赖图。⇒ 已把 `build/src/rust/target` 加进
   缓存路径。
10. ⚠️ **required check 名从 `CI / build-windows` 变成 `F11QA / f11qa`** —— 若将来建了
    规则集/分支保护，**必须用新名字**（旧名字已无 workflow 产出它 ⇒ 会被永远判
    "Expected"）。**当前本仓没有任何规则集/分支保护**（业主 2026-11-25 裁决：单人
    仓库不设）⇒ 这一条现在**没有实际影响**，门槛改由发版流水线自己承担，见下节。
11. **f11qa.yml 的触发分支收窄为 `[main]`**（其余四个远端分支已不存在，实测
    `git ls-remote --heads origin` 只回 `refs/heads/main`）。

### 发版门槛（本仓**没有**分支保护 —— 门槛写在 `release.yml` 里）

> **业主裁决（2026-11-25）**：本仓是单人仓库，**不设** GitHub 规则集 / 分支保护
> （Rulesets 与 Branch protection rules 都是空的）。门槛不靠 GitHub 的保护规则，
> 而靠发版流水线自身的依赖链。

`release.yml` 的 job 依赖链（`continue-on-error` 计数 **0** ⇒ 没有一步能被软失败）：

```
preflight ──► gate-ci ──► build ──► release (Tag + Release)
                │            │          └── 建 tag + GitHub Release + 附 zip
                │            └── 从零重跑 Release 构建 + ctest -LE perf（exit $ctestExit）
                └── scripts/check_release_gates.py --sha ${{ github.sha }}
                      ⇒ 要求「dispatch 时那个确切 commit」的 F11QA run 已完成且成功
                        + Pages 绿；红 ⇒ 立即 exit 1；还没跑 ⇒ 轮询到超时 ⇒ exit 1
```

⇒ **fail-closed**：F11QA 不绿 ⇒ `gate-ci` 失败 ⇒ `build`/`release` 被跳过 ⇒ **既不产生
tag，也不产生 Release**；tag 由 `release` job 用 GitHub API 的 `tag_name` 创建 ⇒ 不可能
先有 tag 再补 CI。`build` 还会**从零重编 + 重跑 ctest** ⇒ 出货二进制是独立验过的。

**唯一绕过点**：手工 `git tag` + `git push --tags`（或 `git push --follow-tags`）能造出
CI 之外的 tag —— 单人仓库属**纪律**问题，机制拦不住。

⚠️ **推论**：`main` 上的 F11QA 一旦红，**v2.0.9 这类发版就会被这条门禁挡住**
（2026-11-25 首次 CI 就红在新增的 Rust 门禁那一步 ⇒ 修完才谈得上发版）。

### 十七个坑

1. **不加载 MSVC 环境就连标准库头都找不到**（`cl.exe` 在，`INCLUDE` 不在）。先 `call vcvars64.bat`。
2. **`cargo test -p fceux11-rust` 必须加 `--no-default-features --features gba`**。默认 feature
   `direct-adapter` 引用只有 C++ 链接才有的 `kagami_bridge_*`，测试二进制直接 LNK2019 链不过。
3. **`ctest` 不在 PATH**，在 `D:\Program Files\CMake\bin\`。
4. **跑 `build/tests/*.exe` 要把 `vcpkg_installed\x64-windows\bin` 前置到 PATH**，否则 `0xC0000135`。
5. **仓库在 HEAD 上本来就不是 rustfmt-clean 的**，`cargo fmt --check` 不能当门禁。
   只保证**自己新写的行**符合 rustfmt，别整仓跑 `cargo fmt`。
6. **Ninja 对头文件变更不可靠**：改完 `src/version.h` 之类的「只被头文件引用」的值，
   可能不会触发重编，链接日志有 `Linking` 而二进制里还是旧值。改完要回**产物**里确认。
7. **`build/` 的 Ninja 定位可能漂移，且 MSVC 升级会让既有测试编不过**（记为 **L11**）。
   症状：`CMAKE_MAKE_PROGRAM-NOTFOUND` → 「Generator: build tool execution
   failed」；修好后又见 `C2220 以下警告被视为错误`，出自 **MSVC 14.51** 的
   `__msvc_ostream.hpp` / `chrono`。**这不是 v2.0 改动引起的** —— 判据是
   `git stash` 后在干净树上能否复现。Ninja 本体在
   `…\BuildTools\Common7\IDE\CommonExtensions\Microsoft\CMake\Ninja\ninja.exe`。
8. **查符号前先确认 CMake 用的是哪一份 `.lib`。** S0 时期 `build/` 下留过 4 份实验产物
   （`s0p_target` / `s0_exp3_target` / `s0_probe_target2` / `build\src\rust\probe`），
   都只含 5 个探针符号；我按「找第一个 .lib」的写法查，差点报出一个不存在的缺陷。
   CMake 真正链接的是 `src/rust/CMakeLists.txt:34` 的 `${CMAKE_CURRENT_BINARY_DIR}/target`
   下的 `release\fceux11_rust.lib`。*（那 4 份现已清理，当前 `build\` 下只有一份。）*
9. **GBA 的 C ABI 是手写在 `build.rs` 里的，加导出函数必须同步两处**。
   cbindgen 只对**成员 crate** 跑，根 crate 的 ABI 它从不指向。两个后果：
   - **`build.rs` 的 `rerun-if-changed` 必须含 `src/gba`**（现已补）。漏了它就变成
     **库重编了、派生的 `fceux11_rust.h` 却没重生成** —— 符号在 `.lib` 里、头文件里
     没有声明，C++ 侧能链接不能调用，全程零报错。
   - **`src/gba/ffi.rs` 的 `drift_guard` 靠扫源码发现导出，不要把它改回手写清单。**
     手写清单比手写生成的头文件，两边同源漏掉新项就互相抵消、断言照样全绿。改完 ABI
     后自查：`dumpbin /linkermember:1 build\src\rust\target\x86_64-pc-windows-msvc\release\fceux11_rust.lib`
     的 `gba_*` 数量应与 `src/rust/fceux11_rust.h` 的声明数一致（当前 **34**）。
10. **生成头 `src/rust/fceux11_rust.h` 被两个独立的 cargo target 目录共用**，
    **谁最后跑谁写这个文件**（`cargo test` 用 `src/rust/target`，CMake 用
    `build\src\rust\target`）。于是它可以**一边被重新生成、一边留着另一份旧的** ——
    我改完 `build.rs` 的错误码之后 `ctest` 绿、头里却还是 `GBA_ERR_STATE 4`。已补
    `the_error_codes_reach_the_generated_header` 守这一条。**改完 `build.rs` 请直接查
    头文件的内容，不要假定构建跑过就等于它更新了。**
    **⚠️ r11 补录的变体（2026-11-14 实测）**：改成员 crate 的 **FFI 签名**（如 V23 给
    `fceux11_rust_debug_log_cd_data` 加参）后，**首次全量构建可能撞头重生成竞态**——
    ninja 把 C++ 编译与 cargo/cbindgen 步骤并行，`debug.cpp.obj` 读到**旧头** ⇒
    `C2660 函数不接受 15 个参数`。判据：报错引用的头行号处**当前内容已是新签名**（头 mtime
    晚于源文件编辑）⇒ 直接重跑构建即可，不要去手改生成头。
11. **不要用 PowerShell 的 `WriteAllText` / `WriteAllLines` 改仓库里的源文件。**
    前者会剥掉 UTF-8 BOM，后两者按 `Environment.NewLine`（CRLF）重排行尾。
    **⚠️ 行尾口径已更正（2026-11-06 实测）**：「仓库是 LF」只对 **git blob 存储**成立
    （blob 内无 CR 字符）；**工作树文件因 `core.autocrlf=true` 且仓库无 `.gitattributes`
    ⇒ 检出后统一是 CRLF**（抽样 20 个 `src/**` 源文件：纯 CRLF 20、纯 LF 0）。
    当年计划文档被搞成 885 插入 / 876 删除，根因是**行尾被整体重写**（不是内容大改）。
    **判据**：改了文件后先看 `git diff --numstat` —— 插入/删除行数远超真实改动量
    ⇒ 就是行尾被动了。**用编辑工具原地替换，或改完立刻核对行尾**；
    `git apply` 移植补丁时注意源副本的行尾形态（CRLF 副本的补丁会把目标写成 CRLF）。
    今天为此返工三次。
    **⚠️ r10 补录的变体（2026-11-17 实测）**：**脚本用「整段重渲染」的方式重写仓库文件时，
    若新片段的行尾与原文件不同，**整文件会变成混合行尾**（本次：`ines_data.rs`
    变成 CRLF 1055 + LF 1391）⇒ **`git diff --numstat` 看不出来**（`core.autocrlf` 会把
    两边都规范化 ⇒ 仍显示 +116/−6），**但工作树已被污染** ⇒ 下一个人用任何按行尾工作的
    工具都会踩雷。**判据**：脚本改文件后立刻回查 `CRLF=` / `LF-only=` 两个计数，
    **两者必须有一个为 0**；**修法**：脚本读文件用 `newline=""` 保持原样，写回时
    **沿用原文件的主导行尾**（本次：读出原文件是全 CRLF ⇒ 渲染时就用 `\r\n`），
    并把临时备份写到 `Research_only/`（**别落在 `src/` 里**，否则会被 git 当成未跟踪文件）。
12. **本机 `ninja -j 12`（默认并行 = CPU 数）会在归档阶段偶发 `LNK1104 无法打开 xxx.lib`。**
    2026-11-06 实测：症状是**连续失败在不同的 `.lib` 上**（先 `fceux11_utils.lib`、
    后 `fceux11_boards.lib`），且**手动单跑同一条 `lib.exe` 命令却成功**（EXIT=0）——
    即多个 `lib.exe` 并发归档时争写同一输出。**解法：`ninja -C build -j 1` 串行构建**，
    本轮所有构建均用 `-j 1`，稳定通过。**判据**：LNK1104 且手动跑同一命令能过 ⇒ 并发归档冲突，
    别去清缓存或改构建配置（**L11 的判据仍适用**：先在干净树上确认不是自己改动引起的）。
    **⚠️ r13 补录的变体（2026-11-14 实测）**：**被取消/超时的后台构建任务会留孤儿
    `ninja.exe`/`link.exe` 进程**（一个 3.3 GB 的大链接能跑十几分钟），继续争写同一批
    `.lib` ⇒ 新构建连环 LNK1104、且 `.obj` 时间戳新于源码却编的是旧内容。判据补一条：
    连环 LNK1104 且错误点漂移时，先 `tasklist` 查 ninja.exe/link.exe 残留，`taskkill /F`
    后 `-j 1` 串行重跑即净——孤儿产物本就是要被正确树覆盖的，杀掉无损。
13. **改 `fceux11_core` 之后要做整体重链时，可能撞上 MSVC 的 LTCG 病态。** 某些目标的链接
    以 `link.exe exit -1` 失败且**没有一条 LNK 报错**，只留下一个 **2 MiB 的不可用 `.exe`**
    （⇒ 跑起来报「文件或目录已损坏」）。2026-11-14 实测命中的是
    `fceux11_input_famicom_mic_test`（v2.0.4 V6 加的麦克风锁测试），与 `src/bus.cpp` /
    `src/ppu_sprite_lut.cpp` 早已规避的「c2.dll 从 IL 物化出 2 MB 假镜像」同族。
    **判据**：链接失败无 LNK 消息 + 产物恰好 2 MiB + 运行报「文件损坏」⇒ 就是它。
    **解法**：按仓库既有先例给该 TU 加 `/GL-`（不进全程序优化）——
    `tests/CMakeLists.txt` 里 `set_source_files_properties(<该 TU> PROPERTIES COMPILE_FLAGS "/GL-")`
    ⇒ 链接恢复正常（产物 4.9 MB 可执行，ctest 39/39 全绿）。
    **⚠️ 附带成本认知**：本机 Release 开着 LTCG（`CMakeLists.txt:91-92`
    `CMAKE_INTERPROCEDURAL_OPTIMIZATION_RELEASE ON`）⇒ **每个 exe 的链接都是一次全程序优化**
    （实测单 exe 5–25 min；40+ exe 的整体重链 ≈ 30–60 min；本机**没有 ccache**）⇒
    改核心库后要给足时间，**别中途取消**（取消会留孤儿 link.exe，见坑 12）。
14. **Windows 上写含中文的 `.ps1` 必须带 BOM。** PS 5.1 按系统 ANSI（GBK）读**无 BOM** 的
    `.ps1` ⇒ 中文注释/字符串变乱码，而且乱码里的某些字节会**直接破坏语法**
    （实测报 `Unexpected token '}'` 这类与中文毫无关系的解析错，极难定位）。
    **修法**：落盘后补 BOM（`[IO.File]::WriteAllText($p,$t,(New-Object Text.UTF8Encoding($true)))`），
    或干脆把脚本注释写成纯 ASCII/英文（自写的一次性脚本建议后者，从根上避开）。
    同族：**函数名别撞内置别名**（`Measure` 撞 `Measure-Object` ⇒ 报
    "A positional parameter cannot be found"）。
15. **`tests/tests.json` 是「半手工维护」的产物，而生成器已严重过时——直接重跑它会
    「打断 88 条用例 + 翻转 15 条 `failure_means`」（2026-11-14 r15 实测）。**
    分类：**85 条 `input.binary` 还是旧名**（`fceux11_*` → 现已是 `f11qa_*`，生成的清单
    指向**不存在的二进制**）· **84 条 `input.args` 缺失** · **83 条 `input.working_dir` 不同**
    · **15 条 `failure_means`**：产物是 `advisory`（业主裁决降级），生成器仍是 `blocking`
    ⇒ **改判红体系与 grade 语义**；另有 15 条 `known_limit` / 15 条 `provenance` 属
    **手工维护层**（带日期的溯源记录，生成器不持有）。
    r15 已把「丢 3 条用例（121/122/123）」的雷排掉（生成器现在覆盖全部 123 条且这三条
    **逐字一致**，用例清单的顺序+集合也与产物完全一致），**并给生成器加了硬护栏**：
    直接写 `tests/tests.json` 时先比对现产物，发现上述漂移就**拒绝覆盖**并打印报告
    （EXIT=2，产物逐字未动）；要看生成结果请写到别的路径
    （`python scripts/phase2_build_tests_json.py /tmp/gen.json`）。
    ⚠️ **「生成器对齐」（把 133 处按产物为准回填）仍未做** ⇒ 属独立工作项，
    且 **15 条 `failure_means` 属期望值变更 ⇒ 需同级评审**（改动会改 grade 语义）。
    ⇒ **在完成对齐之前，谁都不要直接跑这个生成器覆盖产物。**
16. **Rust 工具链漂移会打穿 C++ 链接契约 —— `native-static-libs` 必须显式接线，
    且 CI 的 Rust 版本必须锁定。**
    2026-11-15 实测：GitHub F11QA job 报红，**本仓代码零改动**。根因链（逐环实测）：
    CI 的 `dtolnay/rust-toolchain@stable` 于 2026-11-14 从 1.99.1 自动升到
    **1.100.0** → 1.100 的 std 改用 `WaitOnAddress`/`WakeByAddress*` 做线程挂起 →
    `fceux11_rust.lib` 里多出三个 `__imp_*` 未定义符号 → **rustc 不为原生 import
    library 写 `/DEFAULTLIB` 指令** ⇒ MSVC 的 link.exe 不会自己补 → 链接行缺
    `synchronization.lib` ⇒ 5 个 F11QA runner 全部 `LNK1120` ⇒ 构建中断、
    迁移矩阵根本没产出 ⇒ R4 gate 报「矩阵未产出」而红。
    - **权威清单**（不凭记忆列，和纪律 4 同族）：
      `cargo rustc --release --target x86_64-pc-windows-msvc --features direct-adapter,gba --lib -- --print native-static-libs`
      ⇒ 1.100.0 = `kernel32 ntdll userenv ws2_32 dbghelp **synchronization**`。
    - **接线**：`src/rust/CMakeLists.txt` 导出 `FCEUX11_RUST_NATIVE_LIBS`；
      `src/CMakeLists.txt` 把它与 `${FCEUX11_RUST_STATIC_LIB}` **写在同一次
      `target_link_libraries` 调用里**（PUBLIC ⇒ 引擎 / GUI / 全部测试目标继承；
      同一次调用还保证 import library 排在静态库**之后** —— 链接顺序敏感）。
    - **CI 侧**：`f11qa.yml` / `ci.yml` 的 Rust 版本改为**显式锁定**（`RUST_TOOLCHAIN`
      环境变量，并进缓存 key）⇒ 工具链升级从此是「显式决定」，不是「被悄悄改掉」。
      升级 Rust 的动作顺序：先取 `native-static-libs` 清单 → 同步原生库列表 →
      再改版本号（顺序反了就会重演本次事故）。
    - **验证姿势**（本轮实测有效，别只读代码猜链接器行为）：用本机 `cargo +nightly`
      （与 CI 同一版本列车）出一份 1.100 产物，**拿 CI 的完整链接行**（含
      Qt/SDL/`fceux11_*.lib` 全套）在本机 link 一遍 —— 1.99 产物过 / 1.100 产物红 /
      加 `synchronization.lib` 过，三腿把机制钉死。
    - ⚠️ **判据陷阱**：本机 rustc（1.99.0）与 CI 不同 ⇒ **本机构建绿 ≠ CI 绿**。
      本次本机构建一直是绿的，直到把 1.100 产物换进 `build/` 树才复现出来。
    - ✅ **修复后 CI 读数**：提交 `8ade0fd`（wip204）触发的 F11QA 运行 **#99 全绿**
      （21:03:01→21:37:38Z，34m37s）：Build C++ / CTest / Blargg 套件 / 迁移矩阵 /
      **R4 gate** 全部 success —— 这是 v2.0.4 线**第一次**拿到 F11QA 矩阵读数
      （此前 #97、#98 都死在同一个链接错误上）。
17. **Windows 上「跑在 Git Bash 里」的工具会遮蔽同名 Windows 工具 —— `link.exe`
    是其中最贵的一个。**
    - **症状**：GitHub Actions 的 Windows runner 上，`shell: bash` 会让
      `C:\Program Files\Git\usr\bin` 排在 MSVC 的 bin 目录**前面**。而 Git 的
      `usr\bin\link.exe` **不是链接器**——它是 MSYS 的 `ln`（`ln` 的硬链接），
      用法是 `link FILE1 FILE2`（建链接）。cargo 按名字调 `link.exe` ⇒ 拿到它 ⇒
      每个**带 build script 的 crate**（proc-macro2 / quote / crc32fast / getrandom …）
      链接失败：
      ```
      note: /usr/bin/link: extra operand '…\build_script_build…rcgu.o'
      error: could not compile `proc-macro2` (build script)
      ##[error]Process completed with exit code 101.
      ```
      2026-11-25 实测：v2.0.9 新加的 Rust 门禁第一步就是这个错，**整条流水线
      只红在这一步**（ctest 55/55、R4 gate、迁移矩阵、blargg 全绿）。
    - **判据**：报错里出现 `/usr/bin/link:` ⇒ 是 MSYS 的 link，不是微软的。
      `where link.exe` 在 runner 上会看到 Git 的那个排第一。
    - **修法**：**用默认 shell（pwsh）**，别用 `shell: bash`；MSVC 的 bin 目录在前时
      同一条命令正常。本地复现姿势（`Research_only/link_probe/`）：把
      `C:\Program Files\Git\usr\bin` 放到 PATH 最前 ⇒ 复现**逐字相同**的错误；
      把 MSVC 的 bin 放前面 ⇒ `Finished test profile`。
    - **同族**：坑 15 记的 `shutdown.exe` 被 MSYS 吞掉 `/s /t /c`；
      同理还有 `find` / `sort` / `link` / `tar` 等同名工具。**凡是要调用 Windows
      编译链的步骤，shell 一律用默认（pwsh）**。

## 纪律（这几条都是被违反过之后写下来的）

1. **先只读调查 + 出 PLAN，用户拍板后再动文件。**
2. **先记入 §十四 变更记录，再改计划**（计划 §十四末尾的「定稿后的变更纪律」）。
   出口判据的改写也要记，不许静默放宽。
3. **变异验证**：每条新锁测试都要能把「修复前的值」改回去并看到它转红。全绿不算证据。
   **推论：一条「通过原因和断言名字不是同一条路径」的测试是无效的** —— 我写过两条：
   一条把被断言的守卫删掉它照样全绿，一条断言的是另一条代码路径（详见 §十四 r43 与
   S3-1 实施记录）。变异时留意这一类。
4. **不凭记忆写位级格式。** 取不到权威材料就**停下来记录**，不要写。已犯过两次
   （LZ77 头解析连续读错 GBA 与 NDS 两套布局，详见 §十四 r12 / r13），第三次是
   2026-10-01 想消 L6 而**取不到 SIO/声音寄存器的复位值表**（GBATEK 对本工具 403，
   镜像只给寄存器映射）—— 那一轮的失败过程记在 §十四 r43 ② 与 §9.1 的 L6 条里。
   外部参考实现只**读不抄**（mGBA 是 MPL-2.0，与本项目许可不相容）。
5. **测试向量按字段拼装，不手写字面量。** 手算错误在本项目已发生两次，
   而且两次都被自己写的测试盖章通过。
6. **`extern "C"` 出口面必须能被安全调用**：符号在 lib 里是最弱的一档判据；
   导出函数 panic 会在 `extern "C"` 帧里无法 unwind，直接带走整个进程。
7. **NES 侧零回归**是不可变式 1：任何 GBA 改动后都要跑 `ctest`。
8. **分层别越界**（2026-10-01 实测两次）：`gba_load.cpp` 属于 `fceux11_core`，
   **核心库不能依赖 Qt 驱动**。我曾在那里调 `WriteSound`，编译过、链接炸了 ——
   4 个 F11QA 测试可执行文件链接 `core` 而不链驱动，每一个都 `LNK2019`。
   **需要驱动的东西就写在驱动层。**
9. **会误报的守卫等于没有守卫** —— 它只会被关掉。`gba::decoupling` 的第一版把
   `Format_RGBA8888`、`PRGBanks`、`logBankNumCbox` 判成「提到 GBA」，报了 11 个文件；
   后来又发现它**太松的另一半**：`sdlGbaTexture` 匹配不上任何判据，**一个 GBA 专属
   成员可以完全躲开守卫**。判据要**大小写敏感 + 前缀锚定**，匹配前**先剥掉注释与
   字符串字面量**，并且**宁可漏也不要误报**。
10. **编不过的测试等于不存在，「全绿」也可能是从没跑过。** `gba-core` 的 242 项单元
   测试因为 vendor 时丢了 `[dev-dependencies]`（`pretty_assertions`）而**根本编不过**，
   而门禁只跑根 crate，于是它们「不存在」而不是「失败」，没有任何一层报警。**加一条
   门禁命令不等于它会跑** —— 新增门禁后要**当场看到它的测试计数**，计数为 0 或「跑不
   起来」都算没加。这一条与第 9 条同族：守卫失效的两种方式是**误报**与**根本不执行**，
   后者更隐蔽，因为它连红都不红。
   **⚠️ r26 补录的反向实例（2026-11-08）**：`cargo test -p fceux11-rust` **不跑依赖
   crate 的测试**（`fceux11-debug` / `fceux11-media` 是 path dependency，测试模块在
   该命令下不参与编译）⇒ F-2 的 `lock_disasm_mnemonics_256` 与 A5 G3 的
   `lock_resample_interpolation_golden_vector`（各在其 crate 内）**都写好了却一次都
   没被执行过**，且 CI 侧**完全没有 cargo 环节**（`f11qa.yml` 注释自陈「there is no a
   `cargo test` step」）。**「测试写了」与「测试会跑」是两件事** —— 新增锁测试后要确认
   它**落在哪条门禁命令的路径上**；若不在，登记到 AGENTS.md 门禁节（本轮已补两条）。
11. **测量窗口禁止绑 PC / 取指指针（推测态），必须绑架构精确态，并加 armed 标志。**
   2026-10-06 的 v2.0.1 调查里这一条**被同一个坑咬了三次**：AGBA / ROM 探针与单元测试
   都用「PC 到达循环之后那条指令」当退出条件，而 ARM7TDMI 的**取指指针会越过 `BNE`
   投机地取到循环之后的地址** —— 于是「出口」在第一次迭代就触发，读出「循环只跑了一次」。
   第三次的表现最有欺骗性：不是慢，是**报出 12 步/指令这种看起来像重大缺陷的数**。
   两条规矩：① 夹逼用**架构精确态**——寄存器值、内存值，**不要用 PC**；② 退出条件要
   **armed**：机器上电时寄存器常是 0，不先确认「它已经被程序写成目标值」就直接判退出，
   会在第 0 步命中。
   **判据**：一个测量若需要「多跑一会儿看看」才成立，它就没有夹住窗口。
   **同族**：变异验证里「测了改前的值」是同一类错误的另一面 —— 断言的**通过原因**必须
   与它**要验的状态**是同一个可观测量。
12. **「相对比较型」锁测试对「共因变异」结构性无感 —— 要验共享路径上的语义，必须用绝对金标准。**
   2026-11-06 的 A5 G3 实测：`filter.rs` 的三条锁（`lock_fir_pair_scalar_simd_bit_exact` /
   `lock_resample_end_to_end_scalar_simd_bit_exact` / `lock_domain_fallback_on_negative_sample`）
   **全是「此路对彼路」的相对比较**。而 `resample` 的插值公式位于 `if simd_ok{AVX2}else{标量}`
   分叉**之后** ⇒ 标量与 SIMD **共用同一条公式**。于是把插值权重翻转
   （`65536-frac` → `frac`）这条变异让**两边同步漂移**，三条锁**全部全绿**（51/51），
   而探针证明该变异**确实改变了真实输出**（非 no-op）。
   **判据**：断言若只比较「两条都经过被测代码的路径」，它对「该路径自身的语义错误」永远瞎。
   要验这种语义，期望值必须来自**独立参照实现**或**绝对金标准向量**（本轮新增
   `lock_resample_interpolation_golden_vector`：期望值由线性插值定义推导、不调用被测代码）。
   **这是纪律 3 的第三例**（前两例见 r43 与 S3-1 实施记录）—— 且这次连**代码注释里的
   覆盖声明**（「M-D 由 2b 抓住」）都是错的，注释写于实测之前。
   **推论**：写锁测试时，「这条测试声称覆盖 X」必须**实测验证**该覆盖，不能靠推理断言。
13. **门禁的「捕获内容」要验证它非空 —— 全零/静音的 golden 是无牙门禁。**
   2026-11-06 实测：`apu_wav_hq_diff_test` 与 kgmqa-024 低质量 golden 的**捕获样本全为 0**
   （各 799 样本）。真因**不是**「FIR 输入为零」——管线探针实测 FIR 输入是**恒定 DC 4185**
   （非零），是下游 `SexyFilter`（隔直 IIR）把 DC 衰减到 0，且**捕获帧早已收敛**；
   纯 DC ⇒ 任何保持纯 DC 特性的 FIR 变化都不可观测。实证：改 bias / 改系数表 ⇒ golden 仍绿；
   注入 **DC** 偏置 ⇒ 仍绿；注入 **AC** 分量 ⇒ **转红**（通路是活的，机制没坏，缺的是含 AC 的输入）。
   **判据**：新增 golden 门禁必须**断言捕获内容非零**（fail-fast），否则它会在某次
   fixture 更换后静默退化成「哑弹」，且没有任何一层报警。**这与第 10 条同族**：
   守卫失效的第三种方式是「**捕获不到任何东西**」。
   根因侧的可查线索：`tests/fixtures/generate_test_roms.py:251,296` 的 fixture PRG 是
   `0xEA` NOP sled（不写任何 APU 寄存器）⇒ 音频链全程静音。

## 变异测试纪律（mutation testing）

本项目**禁止自造术语**：为验证某条断言会不会红而注入一个单点缺陷，这套做法在业界叫
**变异测试（mutation testing）**，单条注入叫 **变异体（mutant）**，预期「必须变红」
叫 **杀死（kill）**，度量叫 **变异得分（mutation score）**。⇒ **代码与文档一律写
「变异体」，不写「变异腿」**（自 2026-12-23 的 r6 起；docs/history/plans/ 的归档
计划与已发布的 CHANGELOG 段保留原词，不改历史）。

**硬性纪律**：
1. **每条新断言 / 新门禁必须配至少一个变异体**，登记在对应计划的「变异体清单
   （mutation plan）」里（注入点 + 预期红点）。
2. 变异体必须**单点**，**逐字对齐预期红点**；实跑红点与登记不一致 ⇒ 断言本身有问题。
3. 必须**实跑**：注入 → 目标断言红 → 还原 → 绿；只写「应该会红」不算。
4. **未做变异体验证的断言视为未覆盖**；门禁清单里不得出现没有变异体的新断言。
5. 变异体清单随批次走，批次收口时把「已验证 / 待验证」记入计划的变更记录。
