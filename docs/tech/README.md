# docs/tech — FCEUX11 技术知识库

> **STATUS: ACTIVE**（2026-09-19 建库）
> 定位：**长期有效**的技术参考——硬件原理、FCEUX11 具体设计、历史积累的经验性
> 知识（模数、魔数、兼容 hack、已证伪假设）。过程性数据（调查记录、任务报告、
> 一次性审计）一律归档 `docs/history/`，不留在本目录。

---

## 1. 知识库文档

| 文档 | 内容 | 读者场景 |
|---|---|---|
| [cpu.md](cpu.md) | 6502/RP2A03 原理、指令表生成架构、周期账目、中断模型、非官方指令、已知近似 | 改 CPU、排查 CPU 时序 |
| [ppu.md](ppu.md) | 2C02 原理、双引擎（scanline/dot）架构、渲染管线、Loopy scroll、quirk 与魔数 | 改渲染、调 PPU 精度 |
| [apu.md](apu.md) | 五通道原理、帧计数器精度模型、DMC、混音公式、扩展音频 ABI | 改音频、调 APU 时序 |
| [cartridge.md](cartridge.md) | iNES/NES 2.0/UNIF、mapper 双注册制、**UxROM/CNROM/AxROM/CPROM 的 NESdev 规格要点（含 bus conflict 的 submapper 语义）+ 与本仓实现的逐条对照（含 4 处偏差）**、MMC1/MMC3 实现要点、MMC3 IRQ 与 A12、**NESdev 页面快照出处表（不必再下载）** | 加 mapper、改加载器、核对硬件规格 |
| [constants.md](constants.md) | **模数与经验常数总表**：时钟频率、帧时序、APU 序列、混音公式、行为性魔数、性能约束 | 写代码/review 前速查 |
| [precision.md](precision.md) | 精度治理：已知失败面及根因、黄金回归体系、**禁忌清单**、纪律规则、调查数据索引 | 动任何时序代码**之前必读** |
| [F11QA.md](F11QA.md) | F11QA 测试框架：双通道、口径、CI 数字回填纪律、迁移指南 | 测试体系、CI 门禁 |
| [f11qa-runner-protocol.md](f11qa-runner-protocol.md) | ROM runner 调度协议：`$6000` 协议的调用骨架、vendor_state 三态、扩展新协议的落点 | 改 `rom_runner.rs` / 加 ROM 协议 |
| [f11qa-vendor-state.md](f11qa-vendor-state.md) | 78 项 rom-suite 用例的 vendor_state 逐项状态、镜像源 HEAD 与接入路径 | 判断某个 ROM 用例为什么被跳过 |
| [f11qa-accuracy-backlog.md](f11qa-accuracy-backlog.md) | 精度欠账台账：已知失败面、归因与优先级 | 规划精度工作、排期 |
| [multi-machine-integration.md](multi-machine-integration.md) | **接第二台模拟机**：允许耦合的封闭清单、两类守卫（抓「已存在」与抓「缺失」）、跨系统状态读取规则 | 要加新机器 / 改 GBA 接线 |
| [gba-traps.md](gba-traps.md) | **四种让测试看起来在保护你、实际不保护的形态**：夹具固化假设、断言引用被测常量、守卫抓不到缺失、读到函数之外 | 写任何检查之前 |
| [ffi-boundaries.md](ffi-boundaries.md) | **跨 FFI 工程约束**：手写 ABI 与 cbindgen 分工、生成头双 target 争用、大对象出参、栈约束实测、safe vs isolated | 加导出 / 查「符号在却调不到」 |
| [debug-regression-checklist.md](debug-regression-checklist.md) | **调试器手工回归验收清单（A1 门控三合一）**：逐项可照做的步骤 + 绿/红判据 + 代码坐标；含「入口不存在/命名不符」的读码记录 | A1 验收、动调试门控之前 |
| [gba_probe_howto.md](gba_probe_howto.md) | **GBA 探针 HOWTO**：每个 `#[ignore]` 探针的用途、触发环境变量、参数与判读 | 跑 GBA 探针 / 查「探针怎么触发」 |
| [gba-external-test-report-2026-10.md](gba-external-test-report-2026-10.md) | GBA 外部参照实现的对比测试报告 | 评估 GBA 精度时的外部对照 |

阅读顺序建议：新人先 [constants.md](constants.md) 建立量纲，再按任务读对应模块文档；
任何时序/精度改动先过 [precision.md](precision.md) §3 禁忌清单。
**写任何测试或守卫之前，先过 [gba-traps.md](gba-traps.md) §7 的三问。**

## 2. 内容组织约定（每个模块文档四段式）

1. **一、硬件原理**：NESdev Wiki 综合的机器事实（来源页在文档头注明）。
2. **二、FCEUX11 具体设计**：本仓库怎么实现，为什么这样分层，附 `文件:行号` 锚点。
3. **三、经验与魔数**：历史积累的经验值、兼容 hack、性能教训，每条带出处。
4. **四、相关文档**：模块间交叉引用与归档数据链接。

## 3. 维护规则

- 引用源码用 `文件:行号`，行号漂移时以符号名为锚修正；引用归档文档必须用
  自 `docs/` 起的完整路径。
- 新增事实必须能落到四段式之一；纯过程性记录直接进 `docs/history/`
  （规则见 [../history/README.md](../history/README.md) §1）。
- Wiki 内容按 CC BY-SA 引用与改写；行内数值以 Wiki 原页 + 本库实测（blargg、探针）
  双源校对，冲突时以测试数据为准并在此注明。
- 与文档冲突的代码优先怀疑文档过期；发现即修。

## 4. 来源声明

- NESdev Wiki（nesdev.org，CC BY-SA）：PPU rendering / frame timing / scrolling /
  registers / sprite evaluation / OAM / power-up state；CPU / CPU interrupts /
  unofficial opcodes / power-up state / Cycle reference chart；APU 及其子页；
  iNES / NES 2.0 / UNIF / MMC1 / MMC3 / **UxROM / CNROM / AxROM / CPROM**。
  **本地快照与版本号见 [cartridge.md](cartridge.md) §3.1（不必重新下载）**。
- FCEUX11 源码与历史调查数据（`docs/history/`），仓库内部，随代码演进。
