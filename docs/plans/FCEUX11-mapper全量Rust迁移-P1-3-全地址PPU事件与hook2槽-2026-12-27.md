# FCEUX11 — mapper 全量 Rust 迁移 · P1-3 · 全地址 PPU 事件 + 第二扫描线 hook 槽

> **状态：P1-3 完成（r1）· ABI rev 6 的 `EVENT_PPU_FULL` / `EVENT_SCANLINE2` 已可用 · 未迁任何板**
> 计划主线：`docs/plans/FCEUX11-mapper全量Rust迁移-构建计划-2026-12-26.md`（r9）
> 前序：P1-0（rev 6 定档）· P1-1（tick）· P1-2（音频 6 入口）· 基线 `main` @ `d9ae1c2`
> 记录日期：2026-12-27

---

## 〇、结论

1. **Rust 侧零改动**（勘查已证实）：`is_known_event_kind` 在 P1-0 就已含 1|2|3|4；`fceux11_mapper_event` 已把 kind 3/4 路由到 `board.event(kind, a, b, plan)`；MMC3 的 `event_into` 对未知 kind 是 `_ => {}` → 返回空 plan，不报错。本轮只更新了 ffi 事件入口的文档注释，并新增了「不得掩码」的源扫描测试。
2. **C++ 侧新增第二扫描线 hook 槽**：`HookHolder` 加 `hb2` 字段 + `install_hb2`（写 `GameHBIRQHook2`），`release()` 清掉自己安装的 `hb2` 槽（幂等、不碰别人安装的钩子）。
3. **未截码契约双层守卫**：Rust 侧 `the_event_entry_passes_a_unmasked`（读 ffi.rs 事件函数体：必须 `board.event(kind, a, b, plan)` 且不得出现 `0x1FFF`）+ C++ 侧源扫描（任何引用 `EVENT_PPU_FULL` / `EVENT_SCANLINE2` 的 C++ 行不得带 `0x1FFF` 掩码）。
4. **新门禁** `mapper_event_hook2_test`（ctest **74 → 75**）：kind 3/4 接受、kind 0/5/99 仍硬错、0x2ABC / 0x3FFF 全地址被接受、kind 常量互异（4 ≠ 1、3 ≠ 2）、hb2 槽独立性 / 幂等 / 不碰外部钩子。
5. **变异体 4/4 闭合**。

---

## 一、本轮落点

| 项 | 状态 | 说明 |
|---|---|---|
| `fceux11_mapper_event` 接受 kind 3/4 | ✅ 已有（P1-0） | `events.rs` `is_known_event_kind` 已含 3/4 |
| MMC3 板对 kind 3/4 的响应 | ✅ 已有 | `event_into` 的 `_ => {}` → 空 plan，不报错 |
| **第二 hook 槽** | ✅ 本轮新增 | `HookHolder::hb2` + `install_hb2` + `release()` 处理 |
| **PPU 全地址事件** | ✅ 本轮守卫 | Rust 直通不掩码（源扫描）+ C++ 侧不得掩码（源扫描） |
| **scanline2 载荷** | ✅ 本轮常量锁 | kind 4 与 HBLANK(1) 互异；ffi 接受 `(a=scanline, b=scanline_ref)` |

---

## 二、改动清单

| 文件 | 改动 |
|---|---|
| `src/mapper_rust_bridge.h` / `.cpp` | `HookHolder` 加 `void (*hb2)(void)` · `install_hb2(void (*)(void))` · `release()` 清 `GameHBIRQHook2` |
| `src/rust/crates/fceux11-mapper/src/ffi.rs` | 事件入口文档注释补 kind 3/4 说明 · 新 Rust 测试 `the_event_entry_passes_a_unmasked` |
| `tests/f11qa/boards/mapper_event_hook2_test.cpp` | **新门禁**（ctest **74 → 75**） |
| `tests/CMakeLists.txt` | 注册新测试 + `FCEUX11_REPO_SRC_ROOT` 定义 |

---

## 三、变异体（4/4）

| # | 注入点 | 预期红点 | 实跑 |
|---|---|---|---|
| **M-D1** | `is_known_event_kind` 去掉 `EVENT_PPU_FULL` | C++ `mapper_event_hook2_test`「EVENT_PPU_FULL is accepted」 | RED-OK → GREEN-OK |
| **M-D2** | `install_hb2` 写成 `GameHBIRQHook = fn` | C++「install_hb2 sets GameHBIRQHook2」 | RED-OK → GREEN-OK |
| **M-D3** | `release()` 漏清 `GameHBIRQHook2` | C++「release clears both scanline slots」 | RED-OK → GREEN-OK |
| **M-D4** | 事件入口把 `a` 掩成 `a & 0x1FFF` | Rust `the_event_entry_passes_a_unmasked` | RED-OK → GREEN-OK |

---

## 四、验证读数

| 门禁 | 读数 |
|---|---|
| Release 全量构建 | **EXIT=0** |
| `ctest -LE perf` | **75 / 75**（P1-2 的 74 + `mapper_event_hook2_test`） |
| `cargo test -p fceux11-mapper --lib` | **207 / 0**（206 + `the_event_entry_passes_a_unmasked`） |
| 四族冻结指纹 | 逐字不变 |
| 许可证头 | 680 / 58 EXIT=0 |

---

## 五、未做 / 后续

| 项 | 留给谁 | 备注 |
|---|---|---|
| 真实的 PPU 全地址 / hook2 转发 thunk（板级） | **P2** | 90（M90PPU 用 `A>>8` 和 `lastread != A`，依赖完整地址）等板迁移时在各自桥里写 thunk（如 `forward_event(EVENT_PPU_FULL, A, 0)`，不加掩码） |
| P1-4（op 9/10 / op 22/23 / CheatRam） | 待业主确认 | 与 P1-3 文件面不相交（plan.rs / exec / build.rs） |
| P1-5（UNIF 板名表与 profile 下沉） | 待排 | — |

---

## 六、变更记录

| 轮次 | 日期 | 内容 |
|---|---|---|
| **r1** | **2026-12-27** | **P1-3 完成：全地址 PPU 事件 + 第二扫描线 hook 槽。** ① C++：`HookHolder` 加 `hb2` 槽 + `install_hb2`（`GameHBIRQHook2`）+ `release()` 清理；② Rust：ffi 事件入口文档补 kind 3/4；新增 `the_event_entry_passes_a_unmasked` 源扫描；③ 新门禁 `mapper_event_hook2_test`（kind 3/4 接受、kind 0/5/99 硬错、全地址 0x2ABC/0x3FFF 被接受、常量互异、hb2 独立性/幂等、C++ 无掩码源扫描）⇒ ctest **74→75**；④ 变异体 **4/4** 闭合；⑤ 验证：构建 EXIT=0 · ctest **75/75** · mapper crate **207/0** · 四族指纹零漂移。**未迁板、未改 ABI 签名。** |