# FCEUX11 — mapper 全量 Rust 迁移 · P1-1 · tick 入口接线（+ G13 守卫 + 性能基线）

> **状态：P1-1 完成（r1）· ABI rev 6 的 CPU tick 入口已接线 · 未迁任何板**
> 计划主线：`docs/plans/FCEUX11-mapper全量Rust迁移-构建计划-2026-12-26.md`（r7）
> 上一步：`docs/plans/FCEUX11-mapper全量Rust迁移-P1-0-ABI定档-2026-12-26.md`（rev 6 面表）
> 记录日期：2026-12-27 · 基线：`main` @ `f54bde9`

---

## 〇、结论

1. **rev 6 的 `fceux11_mapper_tick` 从「-1 哨兵」变成真实入口**：板子决定（trait `tick`），C++ 执行（`X6502_IRQBegin(FCEU_IQEXT)`）—— 不变式 1「Rust 决定、C++ 执行」。
2. **签名零变化**（rev 6 冻结面未动）：`int32_t fceux11_mapper_tick(MapperCtx*, uint32_t cycles)`。
3. **G13 纯净性守卫双保险**：trait 签名本身不给 tick 任何 plan / bus / 分配器；外加源扫描测试 `tick_impls_stay_pure`。
4. **IRQ 断言腿在 P1-1 就可测**：桥把「决策结果」拆成 `apply_tick_result(rc)`，测试直接驱动它（首个真实 tick 板要到 P3 才有）。
5. **性能基线实测**：裸入口 **2.58 ns/call**、桥蹦床 **4.99 ns/call**（200 万次）。P2 的 ≤ +2% 判据尺子 ≈ **33 ns/call**。

---

## 一、接线形态（四层）

```text
C++ 每指令钩子  ──►  fceu11::mapper_bridge::tick(state, cycles)        [src/mapper_rust_bridge.cpp]
                        │  ctx 为空 → 返回 0（没东西可 tick）
                        ▼
                 fceux11_mapper_tick(ctx, cycles)                     [src/rust/.../ffi.rs]
                        │  ctx 空 → -1（NullPointer，硬错）
                        ▼
                 board.tick(cycles) -> bool                          [trait MapperBoard::tick，默认 false]
                        ▼
                 apply_tick_result(rc):  rc & IRQ_EXTERNAL → X6502_IRQBegin(FCEU_IQEXT)
```

**为什么是「bool」而不是「mask」**：trait 只回答「要不要拉高 IRQ 线」；ABI 的 0/1 数值仍由 `TICK_RESULT_NO_IRQ` / `TICK_RESULT_IRQ_EXTERNAL` 定义（rev 6 冻结面）。

---

## 二、改动清单

| 文件 | 改动 |
|---|---|
| `src/rust/crates/fceux11-mapper/src/dispatch.rs` | trait `MapperBoard` 新增 `fn tick(&mut self, _cycles: u32) -> bool { false }` |
| `src/rust/crates/fceux11-mapper/src/ffi.rs` | `fceux11_mapper_tick` 真实现 + 2 条新测试（tick 已接线、G13 源扫描） |
| `src/mapper_rust_bridge.h` / `.cpp` | 共享桥新增 `tick(BridgeState&, uint32_t)` 与 `apply_tick_result(int)`；`#include "x6502.h"` |
| `tests/f11qa/boards/mapper_tick_entry_test.cpp` | **新门禁**（ctest **72 → 73**）：6 条断言（静默板无 IRQ / null ctx 拒绝 / 桥转发 / 无 ctx 无操作 / IRQ 断言腿 / IRQ 未请求不动线） |
| `tests/f11qa/boards/mapper_abi_v6_test.cpp` | 调用点守卫演进（白名单，见 §三.2） |
| `tests/f11qa/benchmark/mapper_tick_bench.cpp` + `tests/CMakeLists.txt` | **性能基线**：新 bench target `fceux11_bench_mapper_tick` |

---

## 三、守卫

### 3.1 G13 纯净性（两类）

| 层 | 机制 |
|---|---|
| **签名层** | `fn tick(&mut self, _cycles: u32) -> bool` —— 没有 `Plan`、没有 `Bus`、没有分配器 ⇒ 性质上做不出越界 |
| **源扫描** | `tick_impls_stay_pure`（Rust 测）：扫 `src/**/*.rs` 里所有 `fn tick(` 的函数体，命中 `plan` / `Vec` / `Box` / `String` / `vec!` / `alloc` / `fceu11` / `extern` / `bus` 即红 ⇒ 将来 P3 加 tick 板实现时自动受检 |

### 3.2 调用点白名单（G-R5 的 P1-1 演进）

P1-0 的守卫是「**没有任何 C++ 文件调用 rev 6 入口**」；tick 接线后必然被调用一次 ⇒ 演进为：

| 入口 | 允许的调用点 |
|---|---|
| `fceux11_mapper_tick` | **恰好 1 处**，且必须在 `mapper_rust_bridge.cpp`（共享桥蹦床） |
| 6 个音频入口 | **0 处**（P1-2 才接线） |

### 3.3 哨兵断言的演进

`mapper_abi_v6_test` 的「tick 报 not-wired」改为「**null ctx 是硬错**」（`NullPointer` 码恰好等于 -1，与 not-wired 同值 ⇒ 正例移入新测试）；6 个音频入口仍断言 not-wired。

---

## 四、变异体（mutation plan）

| # | 注入点 | 预期红点 | 实跑 |
|---|---|---|---|
| **M-B1** | tick 入口改回返回 `ABI_REV6_NOT_WIRED` | Rust `the_tick_entry_is_wired_and_a_quiet_board_requests_no_irq` | **RED-OK → GREEN-OK** |
| **M-B2** | trait 默认 tick 体里加 `Vec::<u8>::new()`（G13 违规） | Rust `tick_impls_stay_pure` | **RED-OK → GREEN-OK** |
| **M-B3** | null ctx 返回 `TICK_RESULT_NO_IRQ`（静默成功） | Rust `the_tick_entry_is_wired_...` | **RED-OK → GREEN-OK** |
| **M-B4** | `apply_tick_result` 去掉 `X6502_IRQBegin` | C++ `mapper_tick_entry_test`（IRQ 断言腿） | **RED-OK → GREEN-OK** |

**4/4 全杀且还原后全绿。**

---

## 五、性能基线（实测）

`fceux11_bench_mapper_tick`（200 万次紧循环，本机）：

| 路径 | ns/call |
|---|---:|
| 裸 `fceux11_mapper_tick(ctx, cycles)` | **2.58** |
| 桥 `mapper_bridge::tick(state, cycles)` | **4.99** |

**P2 的尺子**：NTSC 一帧 29 780.5 个 CPU 周期 ≈ 9 927 条指令；16.64 ms 的 2% = 0.333 ms ⇒ **≈ 33 ns/call**。当前裸调用 2.58 ns ⇒ 占预算 **≈ 8%**（还要算首个 tick 板的板内计数成本，P2 实测）。

> ⚠️ 这只是单入口微基准；**≤ +2% 的裁决仍归 P2**（用完整帧跑，配真实 tick 板）。

---

## 六、验证读数

| 门禁 | 读数 |
|---|---|
| Release 全量构建 | **EXIT=0** |
| `ctest -LE perf` | **73 / 73**（P0 基线 71 → P1-0 72 → **P1-1 73**） |
| `cargo test -p fceux11-mapper --lib` | **205 / 0**（203 + 2：tick 已接线 + G13 源扫描） |
| 四族冻结指纹 | **逐字不变** |
| `mapper_byte_diff` | 176 案**零漂移** |
| 许可证头 | **680 / 58** EXIT=0 |
| 变异体 | **4 / 4** 全部被杀且还原后全绿 |

---

## 七、本轮未做 / 留给后续

| 项 | 留给谁 | 备注 |
|---|---|---|
| 首个真实 tick 板（35 个 CPU-tick 板之一）走这条入口 | **P3** | P1-1 只接线，不迁板；板子实现 `tick` 时 G13 源扫描自动管辖 |
| P2 的 ≤ +2% 实测裁决 | **P2** | 用完整帧 + 真实 tick 板 |
| CPU 钩子蹦床（`g_cpu.set_map_irq_hook` 指向 Rust 桥）的安装点 | **P3**（首个 tick 板） | P1-1 已备好 `mapper_bridge::tick`，安装点随板落 |
| 音频 6 入口接线 | **P1-2** | 仍返回 -1（not-wired） |

---

## 八、变更记录

| 轮次 | 日期 | 内容 |
|---|---|---|
| **r1** | **2026-12-27** | **P1-1 完成：CPU tick 入口接线 + G13 守卫 + 性能基线。** ① trait `MapperBoard::tick`（默认 false）+ `fceux11_mapper_tick` 真实现（null ctx → 硬错）+ 共享桥 `tick` / `apply_tick_result`；② 新门禁 `mapper_tick_entry_test`（ctest **72→73**）；③ 调用点守卫演进为白名单（tick 仅桥 1 处 / 音频 0 处）；④ G13 双层：签名层 + 源扫描 `tick_impls_stay_pure`；⑤ 变异体 **4/4** 闭合；⑥ 性能基线 bench `fceux11_bench_mapper_tick`：**2.58 ns/call**（裸）/ **4.99 ns/call**（桥），P2 尺子 ≈ **33 ns/call**；⑦ 验证：构建 EXIT=0 · ctest **73/73** · mapper crate **205/0** · 四族指纹零漂移 · license 680/58。**未迁板、未改 ABI 签名、未改版本号、未 push。** |