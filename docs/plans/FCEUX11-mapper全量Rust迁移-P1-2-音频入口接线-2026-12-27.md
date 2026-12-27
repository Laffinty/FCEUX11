# FCEUX11 — mapper 全量 Rust 迁移 · P1-2 · 扩展音频 6 入口接线（+ G14 守卫 + 薄 adapter）

> **状态：P1-2 完成（r1）· ABI rev 6 的 6 个扩展音频入口已接线 · 未迁任何板**
> 计划主线：`docs/plans/FCEUX11-mapper全量Rust迁移-构建计划-2026-12-26.md`（r8）
> 前序：P1-0（rev 6 定档）· P1-1（tick 入口）· 基线 `main` @ `cdcfcbe`
> 记录日期：2026-12-27

---

## 〇、结论

1. **rev 6 的 6 个音频入口从「-1 哨兵」变为真实入口**：trait 六个默认空方法（`audio_fill` / `audio_neo_fill` / `audio_hi_fill` / `audio_hi_sync` / `audio_region_changed` / `audio_kill`）→ ffi 入口校验并转发 → 共享桥薄 adapter `RustExpansionAudio` 把引擎的 `ExpansionAudio` 面映射到六个入口。
2. **签名零变化**（rev 6 冻结面未动）。
3. **G14 守卫双层**：trait 签名不给回调 / 不给 plan / 不给分配器；外加源扫描 `audio_impls_stay_one_way_and_pure`（禁 `extern` / `fceu11` / `callback` / `plan` / `Plan`）。
4. **`count` 语义已定死（本轮最关键的发现）**：legacy `FCEU11_ExpFill(&GameExpSound, end & 0xF)` 的 `count` 是 **4 位子采样相位残余（0..15）**，不是样本数；HQ 的 `hi_fill()` 根本无参数。⇒ adapter 统一传 **`end = (SOUNDTS << 16) / soundtsinc`**（该帧的样本结束位置）；LQ 板写 `out[v >> 4]`、HQ 板写 `out[v]`（索引语义与 legacy 逐位一致）。
5. **quiet board 不碰 buffer**：默认空实现下 `audio_fill(ctx, 4, buf)` 返回 0 且 `buf` 原样不动（测过）。
6. **变异体 4/4 闭合**。

---

## 一、接线形态

```text
引擎 sound.cpp  FCEU11_ExpFill / FCEU11_ExpHiFill / FCEU11_ExpHiSync / FCEU11_ExpRegionChanged / FCEU11_ExpKill
        │ (GameExpSound.expansion = &RustExpansionAudio)
        ▼
fceu11::mapper_bridge::RustExpansionAudio   [src/mapper_rust_bridge.cpp]
        │  end = (SOUNDTS << 16) / soundtsinc   (engine_audio_end())
        ▼
fceux11_mapper_audio_fill / _neo_fill / _hi_fill / _hi_sync / _region_changed / _kill   [ffi.rs]
        │  ctx 空 → -1；out 空且 count>0 → -1；count==0 → 空操件
        ▼
board.audio_*  (trait MapperBoard，默认空实现)  →  写 caller 的 buffer（Wave / WaveHi）
```

### `count` / `out` 契约（定死）

| 入口 | `count` | `out` | 板怎么写 |
|---|---|---|---|
| `audio_fill`（LQ） | `end = (SOUNDTS<<16)/soundtsinc` | 引擎 `Wave`（LQ 域） | `out[v >> 4] += …`，v ∈ [cursor, end) |
| `audio_hi_fill`（HQ） | 同上 `end` | 引擎 `WaveHi` | `out[v] += …`，v ∈ [cursor, end) |
| `audio_neo_fill`（VRC7 LQ） | 调用方给的 count（filter.cpp 的 NeoFill 口径） | `wave` | 同 legacy NeoFill |
| `audio_hi_sync` | — | — | `ts = left` |
| `audio_region_changed` / `audio_kill` | — | — | — |

> ⚠️ **为什么不是「count 个 i32 槽」的字面理解**：P1-0 文档写 `out` 持有 `count` 个 i32 槽——那是**近似**；P1-2 实测 legacy LQ 的 `count` 是 `end & 0xF`（残余），HQ 无参。真实板需要的是 `end`（它读不到全局量），故 adapter 传 `end`。**签名不变，语义在 P1-2 定死**。

---

## 二、改动清单

| 文件 | 改动 |
|---|---|
| `src/rust/crates/fceux11-mapper/src/dispatch.rs` | trait 新增 6 个 audio 方法（默认空） |
| `src/rust/crates/fceux11-mapper/src/ffi.rs` | 6 个音频入口真实现（`audio_out` 校验辅助）+ 3 条测试改动/新增 |
| `src/mapper_rust_bridge.h` / `.cpp` | `RustExpansionAudio` 薄 adapter（`ExpansionAudio` 实现）+ `engine_audio_end()` |
| `tests/f11qa/boards/mapper_audio_entry_test.cpp` | **新门禁**（ctest **73 → 74**）：6 条通道 + 错误路径 + buffer 不被写 + adapter（有 ctx / 无 ctx） |
| `tests/f11qa/boards/mapper_abi_v6_test.cpp` | 6 个音频入口的哨兵断言退役为「null ctx 硬错」；调用点白名单改成：**7 个 rev6 入口各恰好 1 处**（全在 `mapper_rust_bridge.cpp`） |
| `tests/CMakeLists.txt` | 注册新测试 |

---

## 三、守卫

| 层 | 机制 |
|---|---|
| **G14 签名层** | trait 六个方法只拿 `&mut [i32]`（/ ts / 无参）——没有回调口、没有 plan、没有分配器 |
| **G14 源扫描** | `audio_impls_stay_one_way_and_pure`（Rust 测）：扫所有 `fn audio_*` 体，命中 `extern` / `fceu11` / `callback` / `plan` / `Plan` 即红 |
| **调用点白名单**（G-R5 二次演进） | 7 个 rev6 入口此刻**各恰好 1 处 C++ 调用点**且在 `mapper_rust_bridge.cpp`（tick：`apply_tick_result`；音频：adapter 6 方法） |
| **哨兵断言退役** | 6 个音频入口的「not-wired」断言改为「null ctx 硬错」（NullPointer = -1）；正例在 `mapper_audio_entry_test` |

---

## 四、变异体（4/4）

| # | 注入点 | 预期红点 | 实跑 |
|---|---|---|---|
| **M-C1** | `audio_fill` 改回返回 `ABI_REV6_NOT_WIRED` | Rust `the_rev6_audio_entry_points_do_not_touch_the_output_buffer` | RED-OK → GREEN-OK |
| **M-C2** | null ctx 返回 0（静默成功） | Rust `the_rev6_entries_are_wired_and_reject_a_null_context` | RED-OK → GREEN-OK |
| **M-C3** | trait `audio_fill` 体里出现 `plan`（G14 违规） | Rust `audio_impls_stay_one_way_and_pure` | RED-OK → GREEN-OK |
| **M-C4** | adapter 里去掉 `audio_fill` 调用 | C++ `mapper_abi_v6_test` 调用点白名单 | RED-OK → GREEN-OK |

---

## 五、验证读数

| 门禁 | 读数 |
|---|---|
| Release 全量构建 | **EXIT=0** |
| `ctest -LE perf` | **74 / 74**（P1-1 的 73 + `mapper_audio_entry_test`） |
| `cargo test -p fceux11-mapper --lib` | **206 / 0**（205 + 1：G14 源扫描净 +1） |
| 四族冻结指纹 | 逐字不变 |
| `mapper_byte_diff` 176 案 | 零漂移 |
| 许可证头 | 680 / 58 EXIT=0 |

---

## 六、未做 / 后续

| 项 | 留给谁 | 备注 |
|---|---|---|
| 首个真实音频板（vrc6 / mmc5 试点）走这条入口 | **P2** | P1-2 只接线、不迁板 |
| 非静音夹具与音频金标（vrc6 / mmc5） | **B 线（并行 worker）** | `tests/fixtures/mapper_vrc6_audio.nes` / `mapper_mmc5_audio.nes` + `--generate` 捕获（另一提交） |
| P1-3（PPU 全地址 + hook2） | 下一步 | 与 P1-2 共享 `ffi.rs` / `bridge` ⇒ 串行接在后面 |
| P1-4（op 9/10 / op 22/23 / CheatRam） | 待业主确认 | 与 P1-2 文件面不相交，可并行 |
| `neo_fill` 的 count 语义 | **P2** | 目前按 legacy 透传；VRC7 板迁移时实测定死 |

---

## 六bis、B 线（并行 worker）：音频锚补齐（非静音）

**发现（推翻 P0 表述）**：golden_wav/vrc6.wav（734 样本）与 golden_wav_hq/vrc6.wav 全为 0 —— 所有 fixture ROM 的 PRG 都是 16KB 0xEA NOP 雪橇、从不写寄存器（generate_test_roms.py）；四套 wav 金标里唯一有 AC 内容的是 apusq（测的是 DC-blocker）。⇒ P0 写的「vrc6 有音频锚」不成立。

| 项 | 内容 |
|---|---|
| 新夹具 | tests/fixtures/mapper_vrc6_audio.nes（写 $9000-$9002 → VRC6 脉冲1 周期方波）· tests/fixtures/mapper_mmc5_audio.nes（写 $5000/$5002/$5003/$5015 → MMC5 脉冲1）——由 generate_test_roms.py 新增的两个生成函数产出 |
| 测试表 | apu_wav_diff_test.cpp / apu_wav_hq_diff_test.cpp 各加 vrc6a、mmc5a 两 case（60 帧） |
| 非静音断言 | NON_SILENT_CASE → NON_SILENT_CASES[] = {apusq, vrc6a, mmc5a}（LQ / HQ 两个文件同步） |
| 金标捕获 | --generate 实跑：LQ 6/6 · HQ 6/6；新金标 golden_wav/vrc6a.wav、mmc5a.wav · golden_wav_hq/{vrc6a,mmc5a}.{wav,pcm32} |
| 非零核对 | vrc6a.wav 734/734 非零（max 4135）· mmc5a.wav 734/734 非零（max 5512）· HQ 捕获 2527/3196 非零 |
| 既有金标 | 4 个旧文件逐字节未变（git status 仅新增） |
| 验证 | ctest -R apu_wav 2/2 通过 · 全量 ctest -LE perf 74/74 |
| 提交 | 2ec25a5（worker，分支 agent/audio-anchor）→ 合并 94252ec |

> ⚠️ MMC5 夹具依赖 GenMMC5Power 把 PRGBanks 填 0xFF（$8000-$FFFF 映射到 PRG 偏移 0x2000）；若该默认被改，夹具代码会失效（worker 已登记）。

---

## 七、变更记录

| 轮次 | 日期 | 内容 |
|---|---|---|
| **r2** | **2026-12-27** | **B 线合并 + 音频金标入库**：新夹具 `mapper_vrc6_audio.nes` / `mapper_mmc5_audio.nes` + 两个 wav 测试表 + `NON_SILENT_CASES` 扩集合；`--generate` 捕获 LQ 6/6 / HQ 6/6，新金标非零（vrc6a 734/734、mmc5a 734/734）；既有金标逐字节未变；`ctest -LE perf` **74/74**。合并提交 `94252ec` + 金标提交。 |
| **r1** | **2026-12-27** | **P1-2 完成：扩展音频 6 入口接线 + G14 守卫 + 薄 adapter。** ① Rust：trait 6 个 audio 方法（默认空）+ ffi 6 入口真实现（`audio_out` 校验：null ctx / null out+count>0 硬错；count==0 空操作）+ 测试改造/新增（`the_rev6_entries_are_wired_and_reject_a_null_context`、`the_rev6_audio_entry_points_do_not_touch_the_output_buffer`、`audio_impls_stay_one_way_and_pure`）；② C++：`RustExpansionAudio` adapter（`engine_audio_end() = (SOUNDTS<<16)/soundtsinc`，LQ 传 `Wave` / HQ 传 `WaveHi`）；③ **`count` 语义定死**：legacy `fill(count)` 的 count 是 `end&0xF` 残余（非样本数）、HQ 无参 ⇒ adapter 统一传 `end`；④ 新门禁 `mapper_audio_entry_test` ⇒ ctest **73→74**；⑤ 调用点白名单二次演进：7 个 rev6 入口各 1 处（全在 `mapper_rust_bridge.cpp`）；⑥ 变异体 **4/4** 闭合；⑦ 验证：构建 EXIT=0 · ctest **74/74** · mapper crate **206/0** · 四族指纹零漂移 · license 680/58。**未迁板、未改 ABI 签名、未改版本号。** |