# GitHub Pages 新特性文案 · v2.1.0（**已实施**）

> **状态**：**业主 2026-12-07 批准并已实施**。12 个语言页的 whatsnew 段全部替换为
> 2.1.0 的四条目；版本身份串此前已提升到 2.1.0。
> **实施后验证**：`ctest -LE perf` **57/57**（含 `golden_savestate_test` 与
> `savestate_regression_rust_smoke` —— **版本号提升未让存档金标漂移**）；
> 二进制重建后含 `2.1.0`（带引号复查确认**不含** `2.0.9`）；zh-CN 页文本逐字核对与本稿一致。
> **适用页面**：`web/zh-CN/index.html` 的 `<section class="whatsnew">` 段（简体中文为基准），
> 其余 11 个语言版本按同一结构各出一份（不机翻，逐语撰写）。
> **素材来源**：`docs/history/plans/FCEUX11-mapper0-Rust全量移植-构建计划-2026-12-06.md`（r1–r6）
> 与 `CHANGELOG.md` 的 `[2.1.0]` 段。**所有数字均来自实测**。
>
> **顾问审校的三处更正（已并入本稿）**：
> ① 副标题不得写「发布」——2.1.0 尚未打 tag / 发 Release（CHANGELOG 标「待发布」），
>    改用「版本号提升至」；发版当天可改回「发布」。
> ② 删掉「多个真实 ROM」的计数——`mapper_nrom.nes` 是 16 KB 空壳（60 帧哈希全同），
>    只有 `nestest.nes` 有帧级区分度，故不宣称 ROM 数量。
> ③ 删掉「模拟性能与帧时序不受影响」——本次**没有**任何性能或帧时序测量，不可宣称。

---

## 现状（实施前的 zh-CN 段落）

```html
<section class="whatsnew">
  <div class="wrap">
    <div class="whatsnew-head reveal">
      <div class="kicker">本次更新</div>
      <h2>v2.0.9</h2>
      <div class="sub">2026-11-25 发布 · 崩溃现场信息完整留存，整套锁测试前移到发布之前</div>
    </div>
    <div class="whatsnew-list reveal">
      <div class="wn-item">…wn-num 01 / wn-text / h3 / p…</div>
      <div class="wn-item">…02…</div>
<div class="wn-cta reveal">
      <a href="…/CHANGELOG.md">查看完整更新日志 →</a>
    </div>
    </div>
  </div>
</section>
```

---

## 草稿 A（推荐稿，简体中文）

### 标题区

```html
<div class="kicker">本次更新</div>
<h2>v2.1.0</h2>
<div class="sub">版本号提升至 2.1.0 · 模拟器内核开始换血：mapper 0 改由 Rust 实现，游戏表现逐字节不变</div>
```

> ⚠️ 若业主决定在本次一并完成打 tag 与 GitHub Release，则此处改为
> `2026-12-07 发布 · 模拟器内核开始换血：mapper 0 改由 Rust 实现，游戏表现逐字节不变`，
> 并同步核对发布日。

### 条目 01

```html
<div class="wn-item">
  <div class="wn-num">01</div>
  <div class="wn-text">
    <h3>mapper 0（NROM）改由 Rust 实现</h3>
    <p>卡带上的"地址映射芯片"叫 mapper，mapper 0（NROM）是最基础的一种：它没有可写寄存器，内存布局出厂即固定。本版把它的全部逻辑改写为 Rust——上电时算出该把哪几段 ROM 与 RAM 映射到 CPU 可见的地址窗口，再交由 C++ 侧落到总线上。旧的 C++ 实现已整体删除，不存在两份实现跑出不同结果的可能。</p>
  </div>
</div>
```

### 条目 02

```html
<div class="wn-item">
  <div class="wn-num">02</div>
  <div class="wn-text">
    <h3>行为一致性由自动指纹锁定</h3>
    <p>改写前先用旧实现生成一份"行为指纹"，记录画面逐帧内容、工作内存、存档字节与 mapper 状态；改写后每次 CI 都在四种内存初始化模式、真实测试 ROM 上逐项比对，指纹不一致即判定失败。等价性不再依赖人工抽查，等于把"有没有改坏"变成了每次发布都会回答的问题。</p>
  </div>
</div>
```

### 条目 03

```html
<div class="wn-item">
  <div class="wn-num">03</div>
  <div class="wn-text">
    <h3>用户侧无感：画面、存档、录像与旧卡带照常</h3>
    <p>mapper 0 的对外行为与改写前逐字节一致，游戏画面、存档、录像与旧卡带均不受影响。存档头中的版本号只是信息性字段、不参与读取校验，因此旧存档与旧录像照常可读。本次同时新增两项常驻自动校验，并入每次 CI 的发布前检查。</p>
  </div>
</div>
```

### 条目 04（可选，若想把"后续路线"讲出来）

```html
<div class="wn-item">
  <div class="wn-num">04</div>
  <div class="wn-text">
    <h3>为后续卡带芯片改造铺路</h3>
    <p>本次建立的是一套可复用的改造方式：把"决定怎么映射"与"把映射落到总线"分开，前者交给可独立单测的纯逻辑模块，后者留在 C++。其余卡带芯片可沿用同一流程逐个迁移；由于取指与读热路径仍全部在 C++ 侧，取指与画面读取路径未被改写。</p>
  </div>
</div>
```

> 顾问意见：**不得**写「模拟性能与帧时序不受影响」——本次无任何性能或帧时序测量。
> 上面只陈述结构性事实（读热路径未改写），不引申性能结论。

---

## 配套改动（文案通过后一并实施）

| 位置 | 改动 | 状态 |
|---|---|---|
| `web/*/index.html` 第 211 行 `<h2>v2.0.9</h2>` | 改为 `v2.1.0` | 待文案定稿 |
| `web/*/index.html` whatsnew 段 | 替换为 2.1.0 的条目 | 待文案定稿 |
| `web/*/index.html` 的 `sub` 行 | 改为 2.1.0 的副标题 | 待文案定稿 |
| 其余 11 种语言 | 按同一结构各出一份（不机翻，先出中文基准） | 待基准稿通过 |

**版本身份串（title / meta / og / twitter / JSON-LD / 版本徽章）已在 12 个语言页提升到 2.1.0**，
故当前站点处于「版本号 = 2.1.0，而『本次更新』仍显示最后一个已发布版本 2.0.9」的**发布前状态**。
若业主决定暂不实施新特性文案、希望站点完全保持"上一个已发布版本"，则需把 `web/` 的版本身份串
回退到 2.0.9（一次 `git checkout -- web/` 即可回滚）。

---

## 事实核对表（每一句都可回溯到实测）

| 文案中的说法 | 依据 |
|---|---|
| "全部逻辑改写为 Rust" | `crates/fceux11-mapper` 4 个模块：状态机 / 计划编码 / 状态体 / C ABI；旧 C++ mapper 0 已删除（`git show b373257 --stat`） |
| "旧的 C++ 实现已整体删除" | P4 删除 `NromInitLegacy` / `NromPowerLegacy` / `NromCart` / `nrom_cart.h` |
| "行为指纹" | `tests/fixtures/golden_mapper0_fingerprint.json`，2026-12-06 从旧实现捕获 |
| "每次 CI 都跑" | `mapper0_golden_test` 已注册进 ctest；F11QA run `47758803486` 绿 |
| "四种内存初始化模式、真实测试 ROM"（不宣称数量） | `RAMInitOption = 0/1/2/3`；`nestest.nes`（120 帧，帧级哈希有区分度）+ `mapper_nrom.nes`（60 帧，作对照） |
| "逐字节一致" | 48 项探针断言全绿（逐帧 / 末帧 / WRAM / PRG 窗口 / 状态体 / 存档） |
| "旧存档与旧录像照常可读" | `FCEU_VERSION_NUMERIC` 进 FCSX/FM2 头但读取侧只当信息性字段（`version.h` 注释 + `state_file.rs` / `movie.rs`） |
| "不触碰取指与读热路径" | Rust 侧无回调、无函数指针；读热路径仍走共享的 C++ `CartBR`（113/175 个板子共用） |

**没有写进文案的（避免夸大）**：性能提升（本次无性能测量）、新卡带/新游戏支持、帧率变化、
GBA 进展（未在本版范围内）、任何"更快更稳"的形容词。
