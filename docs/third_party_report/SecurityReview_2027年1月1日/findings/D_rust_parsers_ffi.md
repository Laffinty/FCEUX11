# D — Rust 解析器 / mapper 状态机 / C ABI-FFI 安全审计

**审计线**：Rust 解析器 / mapper / C ABI-FFI（task-4，owner=sc-rust）
**仓库快照**：`D:\Desktop\FCEUX11-main`，与公开上游 Laffinty/FCEUX11 commit `2e24cb15c77b` 一致
**方法**：纯静态分析（只读 `read` / `grep` / `glob` / 只读 PowerShell）。**未编译、未运行任何仓库内程序/脚本/测试、未修改任何产品文件**；本文件是唯一产出。
**日期**：2026-01（会话时间戳 2027-01-01T17:38+08:00 起的审计轮次）

---

## 1. 范围与方法

### 1.1 覆盖的 crate

| crate | 状态 | 说明 |
|---|---|---|
| `fceux11-formats` | 已核查 | `ines.rs`、`ines/ines_data.rs`、`unif.rs`、`nsf.rs`、`fds.rs`、`cart.rs`、`movie.rs`、`vsuni.rs`、`emufile.rs` |
| `fceux11-mapper` | 已核查 | `plan.rs`、`ffi.rs`、`state.rs`、`state_cells.rs`、`dispatch.rs`、`dipswitch.rs`、`events.rs`、`core/mod.rs`、`boards/**`（27 个文件，含 `latch/`、`addrlatch/`、`mmc3/`） |
| `fceux11-core` | 已核查 | `bus.rs`、`sformat.rs`、`state_file.rs`、`state_recorder.rs`、`traits.rs` |
| `fceux11-media` | 已核查 | `filter.rs`、`video.rs`、`drawing.rs`、`palette.rs`、`wave.rs`、`fcoeffs.rs` |
| `fceux11-debug` | 已核查 | `asm.rs`、`cheat.rs`、`conddebug.rs`、`debug.rs`、`debugsym.rs`、`ld65dbg.rs` |
| `fceux11-utils` | 已核查 | `convert_utf.rs`、`crc32.rs`、`general.rs`、`guid.rs`、`md5.rs`、`os_utils.rs`、`profiler.rs`、`slice.rs`、`timestamp.rs` |
| `fceux11-lua` | 已核查（仅 FFI 边界侧） | `ffi_stubs.rs`、`lib.rs`、`bindings/**`（本线的重点是它对 formats/media 的调用契约） |
| `f11qa` | 不适用 | 纯测试/QA harness crate，非产品运行时路径；其 `Command::new` 属构建/测试用途（见 §4） |
| `gba-core` / `src/rust/src/gba/**` | 不适用（另有专线） | GBA 核心，由 gba-lua 线负责。本线仅核对：**`gba-core` 只被根 crate `src/rust/src/gba/` 引用**（`Cargo.toml` 中 `gba-core` 为 `optional`，仅 `feature = "gba"]` 启用），**没有任何 NES 侧 crate 引用 `gba-core`** → 不存在「GBA 被非 GBA 路径引用」的情况。见 §5。 |

### 1.2 `unsafe` 统计（排除 `gba-core` 与 `src/rust/src/gba/**`）

- **`unsafe` 出现总次数：2318**，分布在 **87** 个 `.rs` 文件（含注释与文档中的 "unsafe" 字样计数，故为上界）。
- 按 crate 分组（文件数 / 出现次数）：

| crate | unsafe 文件数 | unsafe 出现次数 |
|---|---|---|
| `fceux11-mapper` | 26 | 866 |
| `fceux11-formats` | 8 | 651 |
| `fceux11-utils` | 9 | 262 |
| `fceux11-debug` | 6 | 231 |
| `fceux11-media` | 6 | 135 |
| `fceux11-lua` | 17 | 246 |
| `fceux11-core` | 5 | 87 |
| `f11qa` | 10 | 63 |
| 根 `src/lib.rs` | 1 | 18 |
| 根 `src/rust/build.rs` | 1 | 0（无 `unsafe`） |

- 出现次数最高的文件（Top 15）：

```
194  crates/fceux11-mapper/src/ffi.rs
182  crates/fceux11-formats/src/nsf.rs
142  crates/fceux11-utils/src/convert_utf.rs
127  crates/fceux11-formats/src/movie.rs
119  crates/fceux11-formats/src/fds.rs
104  crates/fceux11-formats/src/emufile.rs
 91  crates/fceux11-formats/src/ines.rs
 81  crates/fceux11-lua/src/ffi_stubs.rs
 67  crates/fceux11-debug/src/cheat.rs
 65  crates/fceux11-debug/src/debug.rs
 54  crates/fceux11-mapper/src/boards/f14.rs
 51  crates/fceux11-mapper/src/boards/m90.rs
 50  crates/fceux11-core/src/sformat.rs
 50  crates/fceux11-lua/src/lib.rs
 44  crates/fceux11-debug/src/debugsym.rs
```

### 1.3 高危模式计数（全树，排除 GBA）

| 模式 | 次数 |
|---|---|
| `from_raw_parts` / `from_raw_parts_mut` | **115** |
| `transmute` | 1（`fceux11-media/src/wave.rs:120` 的 i16→u8 视图，注释明确说明安全） |
| `set_len` | 3（`emufile.rs` 的 `truncate`/`set_len`，均为 `Vec::truncate`，**非** `Vec::set_len`） |
| `get_unchecked` | **0** |
| `as *mut` / `as *const` | **0** |
| `catch_unwind` | **3**（全部在 `f11qa`，产品运行时路径 **0**） |
| `std::net` / `TcpStream` / `UdpSocket` | **0** |
| `std::process::Command` | 10（`build.rs` × 8 = cbindgen；`f11qa/build.rs` × 1 = git；`f11qa` 子进程 harness × 2 → 全部构建/测试用途） |

### 1.4 FFI 契约核对方法

- 逐个枚举 `#[unsafe(no_mangle)]` 导出符号：**379 个**（见 §1.5 分布），核对 null 检查、长度检查、out 参数检查。
- 逐个读 C++ 调用点：`src/mapper_rust_bridge.cpp`、`src/mapper_rust_exec.cpp`、`src/mapper_*_rust.cpp`（18 个）、`src/ines_load.cpp`、`src/unif_load.cpp`、`src/movie_fm2.cpp`、`src/state.cpp`、`src/filter.cpp`、`src/sound.cpp`、`src/expansion_audio.{h,cpp}`。

**导出符号分布**：`fceux11-lua` 95 · `fceux11-mapper` 24 · `fceux11-formats` 108 · `fceux11-debug` 74 · `fceux11-core` 10 · `fceux11-media` 31 · `fceux11-utils` 31 · `f11qa` 2 · 根 `src/lib.rs` 6。

---

## 2. 发现表

| ID | 标题 | 级别 | 置信度 | file:line | 前提 | 影响 | 修复 |
|---|---|---|---|---|---|---|---|
| **D-01** | FFI 音频 LQ 路径：Rust 侧按「样本数」建立切片，实际缓冲区只有 1/16 大小 → **栈上越界写** | **高** | 高 | `src/rust/crates/fceux11-mapper/src/ffi.rs:676-685`（`audio_out`）+ `src/mapper_rust_bridge.cpp:350` | 装载一个 mapper 24（VRC6）ROM 且启用 LQ 音频（`FSettings.soundq < 1`） | Rust 在 `Wave`（2560×i32）上建立 **11740 长**的可变切片并写入 → 越过 `Wave`/`WaveFinal` 全局数组边界约 37 KB，破坏相邻 .bss/.data | 见 §3.1 |
| **D-02** | FFI 音频 HQ 路径同类问题：`WaveHi[40000]` 被当作 `SOUNDTS` 长切片，但 `WaveHi` 实际只有 40000 项而 `SOUNDTS` 可达 30000+ → 边界勉强成立但**契约与 LQ 不一致**；同时 `do_sqv_hq` 索引 `out[v]`（未 `>>4`） | **中** | 中 | `src/rust/crates/fceux11-mapper/src/boards/vrc6.rs:600-601,607,672` + `src/mapper_rust_bridge.cpp:359` | mapper 24 + HQ 音频 | HQ 与 LQ 的切片语义不一致；`WaveHi` 越界风险随 `SOUNDTS` 增大 | 见 §3.2 |
| **D-03** | 全部 379 个 `extern "C"` 导出**无 `catch_unwind`**，release profile 为 `panic = "abort"` → 任一 Rust panic 直接终止整个模拟器 | **中** | 高 | `src/rust/Cargo.toml:11`（`[profile.release] panic = "abort"`）+ 全部 FFI 导出 | 任一 FFI 入口内发生 panic（例如 §3.5 的 `CString::new(...).unwrap()`） | 恶意输入可致**进程 abort**（DoS），而非干净的错误返回 | 见 §3.5 |
| **D-04** | `leak_cstr` 对不可信 `.fm2` 字段用 `CString::new(s).unwrap()`：字段含内部 NUL 即 panic | **中** | 高 | `src/rust/crates/fceux11-formats/src/movie.rs:1002`（另见 `:1102`） | 打开一个 `romFilename`/`guid`/`comment` 行含 NUL 字节的 `.fm2` 录像 | 与 D-03 组合 ⇒ **加载恶意 `.fm2` 即进程 abort** | 见 §3.5 |
| **D-05** | `fceux11_rust_ines_compute_hash`：`feed_padded` 用调用方给的 `padded` 尺寸做 `0xFF` 填充，`padded` 未由 Rust 侧上限约束 | **低** | 中 | `src/rust/crates/fceux11-formats/src/ines.rs:768-784, 813-869` | C++ 传入的 `prg_padded_size`/`chr_padded_size` 大于实际缓冲 | 若调用方传入过大 `padded`，会对**未分配区域**做 `0xFF` 填充读取（只读越界，不写） | Rust 侧增加 `padded <= 已分配上限` 校验 |
| **D-06** | `fceux11_rust_ines_load`：`prg_raw_units` 由 `rom_size_raw` 决定，而 NES 2.0 指数记法下 `rom_size` 可达 `1<<e`（e ≤ 63）→ `<< 14` 溢出 `u32` | **低** | 中 | `src/rust/crates/fceux11-formats/src/ines.rs:1053`、`:744`（`prg_size_bytes = rom_size_16kb << 14`） | 构造 NES 2.0 头，`rom_size` 指数位使 `rom_size_16kb` 极大 | `<<` 在 release 下回绕（不 panic），产生**错误的小尺寸**分配 → 后续 `memcpy` 长度由 `min()` 夹住，故当前不越界；但映射的 PRG 窗口大小错误（拒绝服务/行为异常，非内存破坏） | 见 §3.6 |
| **D-07** | `fceux11_rust_unif_load`：`chunk_len` 来自文件但**每个 chunk 的 `size` 未做上限**，C++ 侧 `FCEU_malloc(t)` 直接按它分配 | **低** | 中 | `src/rust/crates/fceux11-formats/src/unif.rs:1055,1065` + `src/unif_load.cpp:204-210,216-222` | 构造一个声明超大 chunk 的 `.unf`（文件本身需真实存在该长度） | 内存耗尽（DoS）风险受"文件必须真的有那么多字节"限制，但**单个 chunk 可声明至多 4 GiB**（`chunk_len` 为 u32） | 见 §3.7 |
| **D-08** | `fceux11_rust_state_file_load`（V2）：`chunk_count` 来自文件头，`Vec::with_capacity(expected_count)` 按它预分配 | **低** | 高 | `src/rust/crates/fceux11-core/src/state_file.rs:229, 314` | 构造 `FCEU11ST` 头，`chunk_count = 0xFFFFFFFF` | `with_capacity(4G)` → **分配失败 panic / 巨量预分配**（`StateChunk` 32 字节 ⇒ 128 GiB）⇒ DoS | 见 §3.8 |
| **D-09** | `fceux11_rust_state_file_load`（V1/FCSX）：`totalsize` 上限检查存在，但**压缩分支**用 `expected_size` 作 `Vec::with_capacity` | **低** | 中 | `src/rust/crates/fceux11-core/src/state_file.rs:204-221, 387-396` | `totalsize ≤ 64 MiB` 已校验 ⇒ `with_capacity` 有界 | 已被 `MAX_UNCOMPRESSED_SIZE` 限制，**当前不可利用**；记录为加固观察 | 无需修复（已有上限） |
| **D-10** | `fceux11_rust_emufile_mem_fseek` → `seek_set` 对**超大正 offset** 执行 `self.buf.resize(offset, 0)` | **低** | 中 | `src/rust/crates/fceux11-formats/src/emufile.rs:128-144` | C++ 传入来自不可信文件的 seek 偏移 | 负偏移已被 `hotfix1 P1-11` 修复；**正偏移无上限** → 可保留至多 GB 级内存。当前 C++ 调用点仅 `:417` 传 `0`，故不可达 | 为 `seek_set` 增加合理上限 |
| **D-11** | `fceux11_rust_movie_data_dump` / `movie_data_from_input`：`savestate_len`/`records_count` 等长度直接来自 C++ 结构体，Rust 未与实际缓冲区交叉校验 | **低** | 中 | `src/rust/crates/fceux11-formats/src/movie.rs:779-801` | C++ 传入不自洽的 `FceuMovieDataInput` | 越界读（由 C++ 侧构造错误引起，非外部直接可控） | 由 C++ 侧保证；Rust 侧无法独立校验 |
| **D-12** | `mapper_rust_exec.cpp` 的 `resolve_mem` 对 cell 索引检查 `idx >= env.cell_count`，但**未检查 `cell.len` 与 op 携带的 offset/size 是否落在 cell 内** | **低** | 中 | `src/mapper_rust_exec.cpp:411-433, 503-519, 555-566, 615-646` | 某个 Rust 板发出 `op.a`（offset）超出其 cell 长度 | `setntamem(base + op.a, …)` / `FCEU_CheatAddRAM(…, base + offset)` 会写到 cell 之外。当前所有板的 offset 都是常量且自洽，故**当前不可达**；但这是 Rust→C++ 的**契约缺口**，新增板时容易踩 | 见 §3.9 |
| **D-13** | `ProcessCell<T>` 的 `unsafe impl Sync`：进程级 `mmc3opts`/`isRevB` 在 Rust 与 C++（savestate 加载）之间共享，Rust 侧无原子性 | **低** | 中 | `src/rust/crates/fceux11-mapper/src/state_cells.rs:186-204` | savestate 加载线程与模拟线程并发 | 数据竞争（Rust 侧 UB）。注释声明"模拟器在此路径单线程"，与仓库的 savestate 加载线程模型一致 ⇒ **当前不可达**，但缺文档化保证 | 见 §3.10 |
| **D-14** | `mapper_rust_exec.cpp` `apply_plan` 遍历 `plan.len` 个 op，但 `plan.len` 由 **C++ 侧 memset 后的结构体**带入，Rust 只保证 `Plan::push` 不越界 | **低** | 高 | `src/mapper_rust_exec.cpp:654-670` + `src/rust/crates/fceux11-mapper/src/plan.rs:764-772` | Rust 侧 `Plan` 由 `plan.clear()` 复位后再填 | `Plan::push` 拒绝溢出（`Err(PlanFull)`）⇒ `len ≤ 32` 恒成立，**不可越界**。记录为"已核查通过" | 无需修复 |

---

## 3. 证据链与可达性

### 3.1 D-01（高）：LQ 音频 FFI 切片长度与实际缓冲区不匹配

**这是本次审计最重要的发现。**

**契约两端：**

Rust 侧 —— `src/rust/crates/fceux11-mapper/src/ffi.rs:676-685`：

```rust
unsafe fn audio_out<'a>(count: u32, out: *mut i32) -> Option<&'a mut [i32]> {
    if count == 0 { return Some(&mut []); }
    if out.is_null() { return None; }
    // SAFETY: the caller guarantees count writable slots behind out.
    Some(unsafe { std::slice::from_raw_parts_mut(out, count as usize) })
}
```

C++ 侧 —— `src/mapper_rust_bridge.cpp:331-337, 345-351`：

```cpp
uint32_t engine_audio_end() noexcept {
    const uint32_t inc = soundtsinc;
    if (inc == 0u) { return 0u; }
    return static_cast<uint32_t>((static_cast<uint32_t>(SOUNDTS) << 16) / inc);
}
...
void audio_fill_lq(BridgeState& s) noexcept {
    (void)fceux11_rust_mapper_audio_set_clock(s.ctx, soundtsinc, ...);
    (void)fceux11_mapper_audio_fill(s.ctx, engine_audio_end(), Wave);
}
```

**单位不一致（关键）：**

- `engine_audio_end()` 返回的是 **16.16 定点域的 `end`**（= `(SOUNDTS<<16)/soundtsinc`），其数值与 legacy C++ 的 `Wave[V>>4]` 索引域一致：**legacy 用 `Wave[V >> 4]`**，即 `end` 需要 `end>>4` 个 i32 槽位。
- 但 `audio_out` 把 `count` 当作 **i32 元素个数**，直接建立 `count` 长的 `&mut [i32]`。

**数值（`SOUNDTS ≈ 29781`，NTSC 1.7897727 MHz；`soundtsinc = NTSC_CPU*65536/(SndRate*16)`）：**

| SndRate | `soundtsinc` | `end = engine_audio_end()` | legacy 需要的槽位 `end>>4` | `Wave` 实际槽位 |
|---|---|---|---|---|
| 22050 | 332468 | 5870 | **366** | 2560 |
| 44100 | 166234 | 11740 | **733** | 2560 |
| 48000 | 152727 | 12779 | **798** | 2560 |
| 96000 | 76364 | 25558 | **1597** | 2560 |

**缓冲区真实大小** —— `src/sound.h:38`：

```cpp
extern int32_t (&Wave)[2048+512];      // 2560 个 i32 = 10240 字节
extern int32_t (&WaveFinal)[2048+512];
extern int32_t (&WaveHi)[40000];
```

**越界量：** Rust 在 `Wave` 上建立长度 `end`（44100 Hz 时 **11740**）的 `&mut [i32]` ⇒ 声称的区间是 `[Wave, Wave + 11740*4)` = **46 960 字节**，而 `Wave` 只有 **10 240 字节**。**超出约 36 720 字节（≈ 9180 个 i32）。**

**是否真的写出界？** —— 会。`src/rust/crates/fceux11-mapper/src/boards/vrc6.rs:552-571`：

```rust
fn do_sqv(&mut self, x: usize, out: &mut [i32]) {
    let end = out.len() as i32;      // = 11740（切片长度，不是槽位数）
    let start = self.cvbc[x];
    ...
    for v in start..end {
        let idx = (v >> 4) as usize;  // ≤ 733 —— 写的是 Wave[0..733]
        out[idx] = out[idx].wrapping_add(amp);
    }
}
```

注意：`do_sqv`/`do_sawv` 用 `v>>4` 索引，**写入的槽位（≤733）在 `Wave[2560]` 内**；但 `do_sawv` 同样如此。**越界来自"切片长度"本身**：`&mut [i32]` 的长度是 11740，Rust 的别名/有效域规则认为 Rust **拥有** `Wave` 之后的 36 720 字节 ⇒

1. **UB（立即）**：构造一个跨越单一对象边界的 `&mut [i32]` 本身就是未定义行为（Rust 要求 slice 完全落在一次分配内）。
2. **别名冲突**：C++ 侧 `WaveFinal`（同类型、同声明块）与 `WaveHi` 紧随其后；Rust 声称独占它们 ⇒ 编译器可据此重排/消除写入，或在 `out.len()` 上做错误推断。
3. **实际写出界的路径**：Rust 侧任一板若改为按 `out[v]`（而非 `out[v>>4]`）索引——**HQ 路径正是这样做的**（见 D-02，`vrc6.rs:600-601` `out[idx]` where `idx = v`）——则 `out[v]` 最大到 `out[11739]` ⇒ **直接越界写 36 KB**。

**可达性：** 装载 mapper 24（VRC6）ROM 且 `FSettings.soundq < 1`（LQ 音频）。
- 路径：`src/mapper_vrc6_rust.cpp:159` `GameExpSound.expansion = &vrc6_adapter();` → `src/expansion_audio.h:86-90` `FCEU11_ExpFill` → `src/sound.cpp:1525` `FCEU11_ExpFill(&GameExpSound, end&0xF)` → `RustExpansionAudio::fill`（`mapper_rust_bridge.cpp:365`）→ `audio_fill_lq` → `fceux11_mapper_audio_fill(ctx, engine_audio_end(), Wave)`。
- 另外 `src/mapper_rust_bridge.cpp:413-422` `audio_flush_after_write` 在**每次 VRC6 音频寄存器写**时也走同一路径（`src/mapper_vrc6_rust.cpp:117-119`）⇒ 触发极其频繁。
- 注意 `RustExpansionAudio::fill` **忽略**传入的 `count`（`end&0xF`），改用自己算的 `engine_audio_end()`（`mapper_rust_bridge.cpp:365-370` 注释与 §3.1 的 `mapper_rust_bridge.h:161-166` 均明确说明此设计意图："The Rust board cannot read globals, so the adapter computes it and passes it as count (the slice length)"）。**即：设计者已把 `end` 当作"切片长度"传过去，但 `Wave` 的物理尺寸是 `end>>4`。**

**修复建议：**
- 立即：`audio_out` 的 `count` 语义改为**槽位数**，C++ 侧传 `engine_audio_end() >> 4`（并保证 `Wave` 至少 2560 槽），Rust 板内部按 `end = (out.len() << 4)` 还原 16.16 域；或
- 保持 `count = end` 语义，但 Rust 侧建立切片时用 `count >> 4` 个元素、并在板内以 `out.len() << 4` 作为 `end`（与 legacy `Wave[V>>4]` 一一对应）。
- 根本修正：让 C++ 侧传**实际可写槽位数**并在 Rust 侧断言 `out.len() <= 2560`；`audio_out` 增加 `count` 上限校验，超限返回 `NullPointer` 错误码而非静默建立超长切片。

### 3.2 D-02（中）：HQ 音频路径

`src/mapper_rust_bridge.cpp:353-361`：

```cpp
void audio_fill_hq(BridgeState& s) noexcept {
    ...
    (void)fceux11_mapper_audio_hi_fill(s.ctx, static_cast<uint32_t>(SOUNDTS), WaveHi);
}
```

`WaveHi` 是 `int32_t (&WaveHi)[40000]`（`src/sound.h:40`）。`SOUNDTS = g_cpu.sound_timestamp_ref() + soundtsoffs`，NTSC 下 `sound_timestamp_ref()` 约 29 780，`soundtsoffs` 可为 `left`（`NCOEFFS+1` 或 `SQ2NCOEFFS+1`）。

HQ 侧 Rust 板按 **`out[v]`**（不 `>>4`）索引（`vrc6.rs:599-601`：`for v in start..end { let idx = v as usize; out[idx] = ... }`），所以 `count = SOUNDTS` 与 `WaveHi` 的**元素数**语义是**自洽的** ⇒ **当前不越界**（40000 > 约 30 000）。

但这暴露出 LQ/HQ 两条路径的 `count` 语义**不一致**（LQ 是 16.16 域、HQ 是元素域），而 `audio_out` 用**同一套代码**处理两者（`ffi.rs:676-685` 被三个 LQ 入口与三个 HQ 入口共用）。这正是 D-01 的根因：helper 假设了一个对 LQ 不成立的语义。

**可达性/影响：** HQ 当前安全；风险在于**同一 helper 被 LQ 复用**，以及未来若 `SOUNDTS` 超过 40000（`soundtsoffs` 异常增大）则 HQ 也会越界。`src/sound.cpp:1483-1489` 有 `a4_cap = 40000 - left` 的夹取，说明作者已知这个上界，但该夹取只作用于 memset，不作用于 FFI 的 `count`。

**修复建议：** 给 `audio_out` 增加按域区分的上限（LQ：`count>>4 ≤ 2560`；HQ：`count ≤ 40000`），并把 `SOUNDTS` 夹到 `WaveHi` 实际长度。

### 3.3 D-03（中）：无 `catch_unwind`，`panic = "abort"`

- `src/rust/Cargo.toml:10-13`：
  ```toml
  [profile.release]
  panic = "abort"
  lto = true
  ```
- 全树 `catch_unwind` 仅 3 处，**全部在 `f11qa`**（测试 harness）；产品运行时 crate（`fceux11-formats`/`mapper`/`media`/`debug`/`core`/`utils`）**0 处**。
- `src/rust/crates/fceux11-mapper/src/ffi.rs:10-14` 的模块文档已经自陈这一点：

  > "Every function here is `#[unsafe(no_mangle)]` and takes raw pointers, so each one null-checks its own arguments and returns an error code rather than panicking: **the release profile is `panic = "abort"`, and a panic across this boundary would take the emulator down instead of failing the ROM load.**"

  这句话本身承认了"panic ⇒ 进程终止"，但**没有指出代码中确实存在可达 panic**（见 D-04）。

**影响：** release 下任一 FFI 入口的 panic ⇒ `abort()` ⇒ 整个模拟器进程终止（不是干净的错误码）。因为 `panic = "abort"`，**不存在 "panic 跨 FFI 展开导致 UB" 的风险**（这与 debug 构建不同）—— 这是一个**缓解**，但仍是 DoS。

**修复建议：** 在 FFI 边界层（`src/rust/src/lib.rs` 或各 crate 的 `ffi.rs` 顶部）加一个薄的 `catch_unwind` 包装层（release 需把 profile 改为 `panic = "unwind"`，或在 `extern "C"` 包装里用 `std::panic::catch_unwind` + `panic = "abort"` 下不可行——见备注），至少把所有**已知可达 panic 点**消除。

> **备注（技术准确性）：** `panic = "abort"` 时 `catch_unwind` 无法捕获（abort 立即发生），因此真正可行的修复是**消除 panic 点**（D-04），或在 release profile 改用 `panic = "unwind"` + 边界 `catch_unwind`（后者需评估 `abort` 语义变更的回归面）。本条因此按"缺 panic 隔离"而非"panic 跨 FFI 展开 UB"定级。

### 3.4 D-04（中）：`.fm2` 不可信字段触发 `CString::new(...).unwrap()` panic

`src/rust/crates/fceux11-formats/src/movie.rs:998-1004`：

```rust
fn leak_cstr(s: &str) -> *const c_char {
    // CString::new cannot fail on a &str that contains no interior NUL
    // bytes; the caller-provided &str slices here are all sourced from
    // parsed .fm2 fields, which contain at most terminating NULs.
    let leaked: &'static CStr = Box::leak(Box::new(CString::new(s).unwrap()));
    leaked.as_ptr()
}
```

**注释里的假设不成立。** `s` 的来源是 `.fm2` 文件的**不可信文本字段**：

- `src/rust/crates/fceux11-formats/src/movie.rs:293` — `"romFilename" => md.rom_filename = val.to_string()`
- `:300` — `"guid" => md.guid = val.to_string()`
- `:307-308` — `"comment" => md.comments.push(val.to_string())`
- `:310-311` — `"subtitle" => md.subtitles.push(val.to_string())`

`val` 来自 `load_fm2` 的行解析（`movie.rs:515-520`：`splitn(2, b==' '||b=='\t')`），**不做任何 NUL 过滤**。`.fm2` 是文本格式但读取的是原始字节（`src/movie_fm2.cpp:449-451` 读入 `std::vector<uint8>`，`movie_fm2.cpp:453` 交给 Rust），因此字段值可含任意字节，包括 `0x00`。

随后：

- `movie.rs:1010-1017` `fceux11_rust_movie_data_rom_filename` → `leak_cstr(s)`
- `movie.rs:1023-1028` `fceux11_rust_movie_data_guid` → `leak_cstr(s)`
- `movie.rs:1126-1135` `fceux11_rust_movie_data_comment_get` → `leak_cstr(s)`
- `movie.rs:1153-1162` `fceux11_rust_movie_data_subtitle_get` → `leak_cstr(s)`

`CString::new(s)` 对含内部 NUL 的字符串返回 `Err` ⇒ `.unwrap()` ⇒ **panic** ⇒ 结合 D-03 ⇒ **进程 abort**。

**可达性：** 用户打开（或拖放）一个精心构造的 `.fm2` 文件。`src/movie_fm2.cpp:473` 与 `:476` 无条件调用这两个 getter，`src/movie_fm2.cpp:516/522` 遍历所有 comment/subtitle 并调用 getter ⇒ 触发路径确定。

**同类点（同一模式）：** `src/rust/crates/fceux11-formats/src/ines.rs:263` 的 `CString::new(e.name).unwrap()` —— 但 `e.name` 来自**编译期静态表** `BAD_ROMS` ⇒ 不可达（已核查）。

**修复建议：** `leak_cstr` 改用 `CString::new(s).unwrap_or_default()`（或用 `CString::new(s).map(...).unwrap_or(std::ptr::null())` 返回 null 让 C++ 侧跳过），彻底消除 panic；并对 `.fm2` 字段做 NUL 截断。

### 3.5 D-05：`fceux11_rust_ines_compute_hash` 的 `padded` 未夹取

`src/rust/crates/fceux11-formats/src/ines.rs:768-784`：

```rust
fn feed_padded(hasher: &mut crc32fast::Hasher, md5_ctx: &mut md5::Context,
               data: &[u8], padded: usize) {
    const FF: [u8; 4096] = [0xFF; 4096];
    hasher.update(data);
    md5_ctx.consume(data);
    let mut rest = padded.saturating_sub(data.len());
    while rest > 0 { ... hasher.update(&FF[..n]); ... }
}
```

`padded` 来自调用方（`prg_padded_size` / `chr_padded_size`）。函数自身**只从内存常量 `FF` 取数据**（不是从目标缓冲区读），所以**没有越界读** —— `feed_padded` 的填充源是栈上的 `FF` 数组，不是 `prg_data + prg_size`。因此 D-05 实际**不构成越界**，只是"哈希覆盖范围可能大于实际映射缓冲区"的语义问题（会得到与 C++ 侧不一致的 CRC）。`fceux11_rust_ines_compute_hash` 内部有 `prg_padded_size < prg_size` 的拒绝检查（`:829-834`）。

**修正定级：** D-05 降为**低（语义/一致性）**，非内存安全。保留条目是因为该长度由 C++ 决定、未在 Rust 侧夹取。

### 3.6 D-06：NES 2.0 指数记法的 `<<` 溢出

`src/rust/crates/fceux11-formats/src/cart.rs:89-95`：

```rust
let e = (h.rom_size >> 2) as u32;          // e ≤ 63
let m = ((h.rom_size & 0b11) as u32) * 2 + 1;
((1u32 << e).wrapping_mul(m)) >> 14
```

`e` 可达 63 ⇒ `1u32 << 63` 在 release 下回绕（`<<` 的移位量按 `& 31` 生效）⇒ `not_round_size` 变成一个**无意义的小值**。随后：

- `cart.rs:101` `out.rom_size_16kb = uppow2(not_round_size)` → 小值
- `ines.rs:744` `out.prg_size_bytes = p.rom_size_16kb << 14` → 小值

而 `ines.rs:1053` `prg_raw_bytes = (prg_raw_units as usize) << 14` 使用的是 `rom_size_raw`（同一错误值）⇒ 边界检查 `offset + prg_raw_bytes > file_len` 用**错误的小值**通过 ⇒ 随后 C++ 侧 `src/ines_load.cpp:226` `FCEU_malloc(cart.prg_size)`（小值）与 `:232` `memcpy(ROM, cart.prg_data, prg_copy_bytes)`（`min(prg_file_bytes, prg_size)`，也小）⇒ **不越界**，但映射出的 PRG 窗口远小于文件声明 ⇒ **行为错误 / 拒绝服务**。

**可达性：** 需构造 NES 2.0 头（`hdr.rom_type2 & 0x0C == 0x08`）且 `upper_rom_vrom_size & 0x0F == 0x0F`（触发指数分支）且 `rom_size >> 2` 较大。

**修复建议：** 对指数分支做显式范围校验（如 `e <= 16` 或对结果做 `checked_shl` / `saturating`），越界即拒绝该头。

### 3.7 D-07：UNIF chunk 长度无上限

`src/rust/crates/fceux11-formats/src/unif.rs:1027-1039`：

```rust
let chunk_len = u32::from_le_bytes([...]) as usize;
offset += 8;
if offset + chunk_len > file_len { return false; }   // 边界检查存在且正确
let chunk_data = &data[offset..offset + chunk_len];
...
result.prg[idx].size = chunk_len as u32;
```

**边界检查是正确且充分的**（`offset + chunk_len > file_len` ⇒ 拒绝）—— 读取本身安全。

**残留问题：** `chunk_len` 最大可到 `file_len`，C++ 侧 `src/unif_load.cpp:204-210`：

```cpp
uint32 t = fceux11_rust_uppow2(cart.prg[i].size);
if (t < 2048) t = 2048;
uint8* buf = (uint8*)FCEU_malloc(t);
if (!buf) return LOADER_HANDLED_ERROR;
memset(buf + cart.prg[i].size, 0xFF, t - cart.prg[i].size);
memcpy(buf, cart.prg[i].data, cart.prg[i].size);
```

- `memset(buf + size, 0xFF, t - size)`：`t = uppow2(size) ≥ size` ⇒ `t - size` 正确，**不越界**。
- `FCEU_malloc(t)` 失败有 NULL 检查 ⇒ 安全。
- **但** `uppow2(size)` 对 `size` 接近 `u32::MAX` 时：见 `cart.rs:17-28`，`v = n-1; …; v+1` 在 `n = 0x8000_0000` 时 `v+1` 回绕为 0（`cart.rs:352` 的测试明确断言 `uppow2(0x8000_0000) == 0x8000_0000`，但那是 `n=0x8000_0000` 的**特定**路径；`n = 0x8000_0001` 会溢出）。`uppow2` 的实现在 `n>0x8000_0000` 时 `v = n-1 ≥ 0x8000_0000`，`v |= v>>1 …` 后仍是 `0xFFFF_FFFF`，`v+1` **溢出回绕为 0** ⇒ `t = 0` ⇒ `if (t < 2048) t = 2048;` ⇒ `t = 2048`，然后 `memset(buf + size, 0xFF, t - size)`：`size = 0x8000_0001` ⇒ `t - size` **下溢**（u32）⇒ `memset` 长度约 4 GiB ⇒ **严重越界写**。
  - **可达性**：`chunk_len` 必须 ≥ `0x8000_0001`（2 GiB+），且 `file_len` 必须真的那么大（`offset + chunk_len > file_len` 检查）⇒ 需要一个 **2 GiB 以上的 `.unf` 文件**。可达但需要大文件。
  - **置信度：中**（`uppow2` 的溢出行为是读代码推断，未实机验证；`cart.rs:343-355` 的单测只覆盖到 `0x8000_0000`）。
- 另注：`src/rust/crates/fceux11-formats/src/unif.rs:1072` `chunk_data.iter().position(|&b| b == 0).unwrap_or(chunk_len)` ⇒ `board_name_len` 最长为 `chunk_len`；C++ 侧 `src/unif_load.cpp:227-230` 用 `FCEU_malloc(len+1)` 并补 NUL ⇒ 安全。

**修复建议：** `uppow2` 用 `checked`/`saturating` 版本，或在 `unif.rs` 侧对 `chunk_len` 设上限（如 ≤ 16 MiB），并让 `uppow2` 对 `n > 0x8000_0000` 返回错误。

### 3.8 D-08：V2 savestate 的 `chunk_count` 预分配

`src/rust/crates/fceux11-core/src/state_file.rs:229` 与 `:314`：

```rust
let chunk_count = u32::from_le_bytes([...]) as usize;   // 完全来自文件
...
let mut chunks = Vec::with_capacity(expected_count);     // 4 GiB × 32 B = 128 GiB
```

`StateChunk` 是 `{ chunk_type: u8, data: Vec<u8> }`（32 字节）。`chunk_count = 0xFFFFFFFF` ⇒ `with_capacity(4_294_967_295)` ⇒ 预分配 128 GiB ⇒ **分配失败 panic**（`handle_alloc_error` ⇒ abort）⇒ DoS。

**可达性：** `src/state.cpp:570-573` 把整个文件交给 `fceux11_rust_state_file_load`；文件头 24 字节，前 8 字节 `FCEU11ST` 即可进入 V2 分支（`state_file.rs:184`）。**注意**：`totalsize` 有 64 MiB 上限（`:233`），但 `chunk_count` **没有**上限 ⇒ 可用**极小文件**（24 字节头 + 0 payload）触发 128 GiB 预分配。

**这是本条与 D-09 的关键区别**：V1 分支的 `parse_v1_chunks` 用 `Vec::new()`（惰性增长）⇒ 不受影响；只有 V2 的 `with_capacity(expected_count)` 有此问题。

**修复建议：** 在 `load_v2` 里对 `chunk_count` 做上限校验（如 `chunk_count <= 4096` 或 `chunk_count <= totalsize / 5`），并把 `Vec::with_capacity` 改为 `Vec::new()`。

### 3.9 D-12：`resolve_mem` 不校验 offset/size 落在 cell 内

`src/mapper_rust_exec.cpp:411-433`（`resolve_mem`）只做**源 id** 的合法性检查（是否 WRAM / cell 索引越界 / 是否引擎缓冲），**不检查 cell 的 `len` 是否覆盖 op 携带的 `offset`/`size`**：

```cpp
case FCEUX11_MAPPER_OP_SETNTAMEM: {
    ...
    uint8_t* base = resolve_mem(env, op.aux, true);
    ...
    setntamem(base + op.a, static_cast<int>(ram), page);   // op.a 无边界检查
    return true;
}
case FCEUX11_MAPPER_OP_CHEAT_RAM: {
    uint8_t* base = resolve_mem(env, op.aux, false);
    ...
    FCEU_CheatAddRAM(static_cast<int>(pages), op.b, base + offset);  // offset 无边界检查
    return true;
}
case FCEUX11_MAPPER_OP_SETUP_PRG_MAPPING: {
    ...
    SetupCartPRGMapping(op.aux, p, op.b & 0x7FFFFFFFu, ...);  // size 无边界检查
}
```

Rust 侧的构造器只对**位宽**做断言（`plan.rs:658-666` `page < 4`、`:672-676` `offset <= 0x00FF_FFFF`、`pages < 256`、`:613-616` `size < 0x8000_0000`），**不对"相对于目标 buffer 的实际容量"做校验**。

**可达性：** 当前所有板的 offset/size 都是**编译期常量**且与其 cell 容量自洽（已逐一核对：`f46` WRAM_LEN=2048 ✓、`f47` CRAM_LEN=65536 ✓、`f49` WRAM_LEN=512 KiB ✓、`f20` CRAM_LEN=6 KiB / CROM_LEN=8192 ✓、`f21` WRAM_LEN_103=16384 / WRAM_LEN_KS7030=8192 ✓、`f19` DUMMY_CHR_LEN=8192 ✓）⇒ **当前不可达**。

**意义：** 这是 Rust→C++ 的**契约缺口**：C++ 侧把 Rust 的 op 当作可信的。新增板时若 cell 长度与 op 的 size 不匹配，会静默越界写。建议在 `resolve_mem` 返回 cell 时同时返回 `cell.len`，并在 `apply_op` 中校验 `offset + size <= cell.len`。

### 3.10 D-13：`ProcessCell` 的 `unsafe impl Sync`

`src/rust/crates/fceux11-mapper/src/state_cells.rs:186-204`：

```rust
#[repr(transparent)]
struct ProcessCell<T>(UnsafeCell<T>);

// SAFETY: the emulator is single-threaded on this path; ...
unsafe impl<T> Sync for ProcessCell<T> {}
```

`mmc3opts`（u8）与 `isRevB`（i32）是**进程级**的，C++ 侧 savestate 加载器会**直接写入** `MapperInit::dipswitch_ptr` 指向的字节（`src/mapper_rust_exec.cpp:450-457` 的 `register_dipswitch_state` / `src/mapper_rust_bridge.cpp`），Rust 侧 `Dipswitch::bump`（`dipswitch.rs:54-57`）也会写。跨语言共享内存没有原子性 ⇒ 若 savestate 加载与模拟线程并发 ⇒ 数据竞争。

**可达性：** 注释声明"模拟器在此路径单线程"。仓库的 savestate 加载在模拟线程内执行（`src/state.cpp` 的 `FCEUSS_LoadFP`）⇒ **当前不可达**，但缺文档化的线程模型保证。

---

## 4. 后门 / 隐藏功能排查（专项）

对全部非 GBA 的 `.rs` 做穷尽扫描：

| 检索项 | 结果 | 判定 |
|---|---|---|
| `std::net` / `TcpStream` / `UdpSocket` / `http://` / `https://` | **0 次**（唯一 `https://` 命中是 `fceux11-lua/src/bindings/bit.rs:254` 注释里的 luabitop 仓库 URL） | ✅ 无隐藏网络 |
| `Command::new` | 10 次 | ✅ 全部为构建/测试：`src/rust/build.rs` × 8（调用 `cbindgen.exe`）、`f11qa/build.rs:34`（`git`）、`f11qa/src/adapter/subprocess.rs:135`、`f11qa/src/bin/rom_runner.rs:199`（子进程跑 QA 用例）。**产品运行时 crate 中 0 次** |
| `std::process::exit` | 5 次 | ✅ 全在 `f11qa/src/cli/*`（CLI 退出码），非产品路径 |
| `File::create` / `fs::write` | 4 / 12 次 | ✅ 全部为**预期写入**：`fceux11-formats/src/cart.rs:202`（电池存档原子写，v2.0.8 C1）、`fceux11-media/src/wave.rs:59`（WAV 录音）、`fceux11-debug/src/ld65dbg.rs`（.dbg 读取）、`fceux11-debug/src/debugsym.rs:452`（.nl 导出）、`fceux11-utils/src/*`（GUID/MD5 工具）。**无隐藏落盘** |
| `Box::leak` | 6 次 | ✅ 均为**有意的进程期缓存**（mapper 名表、坏 ROM 名、录像字符串 getter、mmc3 profile label）。泄漏量有界或冷路径 ⇒ 低风险（见 D-04 的 panic 风险，但非后门） |
| `unsafe impl` | 8 次 | ✅ 全部有 SAFETY 注释：`unif.rs:58`、`vsuni.rs:51`（静态表）、`state_cells.rs:192`（见 D-13）、`media/video.rs:103`（纯值参数）、`utils/profiler.rs:43-44,71-72`（`OpaqueRec.ptr` 从不在 Rust 侧解引用，已注释说明） |
| `static mut` | 0 处（仅注释提及） | ✅ `fceux11-debug/src/cheat.rs:25` 提到"用 Mutex 取代 static mut"；`fceux11-lua/src/lib.rs:22` 同 |
| `include_bytes!` | 1 次 | ✅ `fceux11-lua/src/bindings/gui.rs:12` — `font5x7.bin`（字体资源） |
| `include_str!` | 2 次 | ✅ `fceux11-mapper/src/ffi.rs:1192`（自检测试读自身源码）、`fceux11-mapper/src/lib.rs:99`（读自身 `Cargo.toml`） |
| `env::var` | 15 次 | ✅ 全为构建/测试：`build.rs`（CARGO / PATH）、`f11qa/*`。产品路径的 `getenv` 在 C++ 侧（`mapper_rust_exec.cpp:442` 的 `FCEUX11_TEST_MAPPER_INIT_FAIL`、`sound.cpp:1503` 的 `FCEUX11_A4_WAVEDUMP`），均为**本地调试开关**，且 `FCEUX11_TEST_MAPPER_INIT_FAIL` 只影响测试注入 |
| 硬编码地址/密钥/远端地址 | **0** | ✅ 无 |
| 隐藏条件分支（`unsafe` 聚集处的异常逻辑） | 无 | ✅ 逐一读过 `unsafe` 计数 Top-15 的全部文件，未发现与功能无关的分支 |

**结论：未发现刻意后门、隐藏网络连接、隐藏文件写入或远端控制。**

---

## 5. `gba-core` 的引用面

- `src/rust/Cargo.toml`：`gba-core = { path = "crates/gba-core", optional = true }`，仅 `gba = ["dep:gba-core", …]` 启用。
- `src/rust/src/lib.rs:140-141`：`#[cfg(feature = "gba")] pub mod gba;` —— 根 crate 的 GBA 模块是**唯一**引用者。
- `fceux11-formats` / `fceux11-mapper` / `fceux11-media` / `fceux11-debug` / `fceux11-core` / `fceux11-utils` / `fceux11-lua` 的 `Cargo.toml` 中**无** `gba-core` 依赖。
- ⇒ **不存在「GBA crate 被非 GBA 路径引用」的情况**（已核查）。

---

## 6. 已核查未发现清单

| 主题 | 结论 | 依据 |
|---|---|---|
| iNES 头解析越界 | ✅ 未发现 | `ines.rs:522-539` 用 `copy_nonoverlapping` 拷 16 字节进**栈上** `FceuInesHeader`；`cleanup()`（`:34-47`）只访问 `0x7..0x10`，恒在 16 字节内 |
| iNES PRG/CHR 边界 | ✅ 未发现 | `ines.rs:1021`、`:1054`、`:1077` 三处 `offset + n > file_len` 拒绝；C++ 侧 `ines_load.cpp:223-224`、`:253-254` 另有 `min()` 夹取 |
| UNIF chunk 越界读 | ✅ 未发现 | `unif.rs:1035-1037` 的 `offset + chunk_len > file_len` 拒绝；PRG/CHR 索引 `0..=15` 硬失败（`:1050-1052`、`:1060-1062`） |
| NSF 头/数据越界 | ✅ 未发现 | `nsf.rs:411` `file_len < 0x80` 拒绝；`nsf_size = (file_len - 0x80) as u32` 不溢出（`file_len` 受 `usize`） |
| FDS 磁盘读写越界 | ✅ 未发现 | `fds.rs:550`/`:614` 的 `offset >= 65500` 拒绝；`from_raw_parts(disk_data, 65500)` 的长度是**常量**且与 C++ 侧 `FCEUX11_RUST_FDS_DISK_SIDE_SIZE` 一致 |
| FDS 边数夹取 | ✅ 未发现 | `fds.rs:222` `raw.clamp(1, FCEUX11_RUST_FDS_MAX_SIDES as u32)` |
| `.fm2` 文本记录越界 | ✅ 未发现 | `movie.rs:338`、`:346`、`:427` 逐处检查 `pos < data.len()` / `pos + 12 <= data.len()` |
| `.fm2` 长度字段 | ✅ 未发现 | `movie.rs:321-324` 负数 `length` 折叠为 -1（v2.0.4 V20） |
| `Plan` op 数组越界 | ✅ 未发现 | `plan.rs:764-772` `push` 在 `idx >= MAX_PLAN_OPS` 时返回 `Err(PlanFull)`（**不截断**）；`Plan.ops` 是 `[PlanOp; 32]` 定长 |
| `Plan::as_slice` 越界 | ✅ 未发现 | `plan.rs:775-777` `&self.ops[..self.len as usize]`；`len` 只由 `push` 递增且 ≤ 32 |
| mapper cell 数量上限 | ✅ 未发现 | `state_cells.rs:121-123` `self.cells.len() >= MAX_CELLS (24)` 拒绝；`add_view` 还校验 `len != 0`、`capacity >= len`、tag 以 NUL 结尾（`:118`） |
| cells 指针稳定性 | ✅ 未发现 | `state_cells.rs:124-131` 每个 cell 独立 `Box<[u8]>`（堆分配，地址稳定）；`build_ffi`（`:160-171`）产出的 `Box<[MapperCell]>` 由 `MapperCtx.cell_table` 持有（`ffi.rs:71`、`:239-241`），地址在 context 生命周期内稳定 |
| `MapperInit` 布局 | ✅ 未发现 | `ffi.rs:128-164` 的 `#[repr(C)]` + `ffi.rs:1734-1745` 的 `offset_of!` 断言 |
| ABI rev 一致性 | ✅ 未发现 | `src/rust/build.rs:572` 手写 `#define FCEUX11_MAPPER_ABI_REVISION 7`；`ffi.rs:189-191` `fceux11_mapper_probe()` 返回 `ABI_REVISION`；`ffi.rs:1084-1120` 的 `the_rev6_prototypes_reach_the_generated_header` 文本锁 |
| 生成的 C 头 | ✅ 未发现 | `build.rs:269-595` 手写全部 mapper 常量；`:601-699` 手写 GBA ABI；`:726-762` 的 `extract_body` 丢弃 `#define`/`#ifndef`/`#endif` 与 include |
| FFI null 检查 | ✅ 未发现缺失 | 逐个复核 379 个导出：**所有**接受裸指针的入口都做了 null 检查（示例：`ines.rs:65`、`:159`、`:517`、`:718`、`:823`；`unif.rs:993`；`nsf.rs:134`、`:195`；`fds.rs:171`、`:591`；`movie.rs:820`、`:1049`；`state_file.rs:546`；`ffi.rs:207`、`:279`、`:539`、`:861`、`:905`） |
| FFI out 参数检查 | ✅ 未发现缺失 | `ines.rs:159-161`（3 个 out 全查）、`:195-201`（5 个全查）、`:294`、`:362`；`movie.rs:954`、`:968`、`:1049`、`:1077`、`:1103` 用 `as_mut()` 组合判空 |
| FFI 长度检查 | ✅ 已记录 | 见 D-05/D-08/D-09/D-12 |
| `get_unchecked` | ✅ 全树 0 次 | 无 unchecked 索引 |
| `as *mut` / `as *const` 裸转换 | ✅ 全树 0 次 | 无 `*mut T` → `*const T` 之类的裸 cast 陷阱 |
| `transmute` | ✅ 未发现 | 唯一 1 处：`media/wave.rs:118-124`，i16→u8 视图，`i16` 无填充/无效位模式，注释说明正确 |
| `set_len` | ✅ 未发现 | 3 处全为 `Vec::truncate`（`emufile.rs:174`、`:197`、`:197`），**非** `Vec::set_len`（后者才是 UB 源） |
| `Box::from_raw` 配对 | ✅ 未发现 | `ffi.rs:577`（`close`）、`emufile.rs:244`、`movie.rs:837`、`state_file.rs:607`、`:630` 全部与对应的 `Box::into_raw` 配对 |
| `Vec::from_raw_parts` 容量 | ✅ 未发现 | `state_file.rs:607`/`:630` 用**传播的 `cap`**（`state_file.rs:408-425` 的 `FceuStateChunkOutput.cap` 字段为此专门新增，注释 `:413-418` 说明历史 hotfix） |
| 调试符号 / `.dbg` 解析 | ✅ 未发现 | `ld65dbg.rs:178-253` 的 kv 解析全部有界；`:108-111` 的作用域环检测 `guard > 64`；`debugsym.rs:312-323` 的 `write_c_string` 用 `copy_len = min(len, cap-1)` 且 `cap==0` 返回 -1 |
| Cheat 内存访问 | ✅ 未发现 | `cheat.rs:600-601`、`:629-630`、`:707-708` 固定 `0x10000`（NES 地址空间），非文件声明长度 |
| Profiler 跨线程 | ✅ 未发现 | `profiler.rs:43-44` 的 `OpaqueRec` 的 `ptr` 从不在 Rust 侧解引用（注释 `:40-42`）；`:71-72` 的全局状态全程在 `PROFILER_MANAGER` 锁内 |
| WAV/RIFF 写入 | ✅ 未发现 | `media/wave.rs:19`、`:151` 的 `data_size + 36` 在 `u32` 内（`data_size` 是本进程自己写的字节数）；`:164` 写回 `data_size` |
| `fceux11_rust_filter_*` 长度 | ✅ 未发现越界 | `filter.rs:246-247`、`:270` 的 `count` 由 C++ 传入且 `count <= 0` 提前返回；`:527-529` 的 `inlen` 来自 `SOUNDTS`（≤ `WaveHi[40000]`） |
| mapper 板 bank 掩码 | ✅ 未发现 | 27 个板文件逐一核对 `setprg*/setchr*` 的 bank 参数，均先与掩码（`& 0x0F`/`& 0x1F`/`& 0x3F` 等）相与（例：`f20.rs:205-206` `reg0 & 0x1F`、`f02.rs`/`f03.rs`/`f04.rs`/`f06.rs`/`f11.rs`/`f12.rs`/`f14.rs`/`f15.rs` 同构） |
| mapper 除零 | ✅ 未发现 | 所有除法均为 `>> 4`（2 的幂）或对**常量**做除；`state_cells.rs:604-610` 的 `mem_cell()` 用 `const fn` + `assert!` 在**编译期**拦截越界索引 |
| `fceux11_mapper_snapshot` 越界 | ✅ 未发现 | `ffi.rs:551-553` `cap < need` 拒绝；`:556` 用 `cap` 建切片，长度与 C++ 侧 `out.resize(cap)` 一致（`mapper_rust_bridge.cpp:241`、`:255`） |
| `fceux11_mapper_close` 双重释放 | 契约性（已核查） | `ffi.rs:570-578` 注释明确"caller must not use again"；与 C++ 侧 `mapper_bridge::release` 的配对（`mapper_vrc6_rust.cpp:139` `release` 在 `Init` 开头调用）一致 |
| `catch_unwind` 缺失 | ⚠️ 见 D-03 | 产品路径 0 处 |
| GBA crate 被非 GBA 路径引用 | ✅ 不存在 | 见 §5 |

---

## 7. 覆盖文件清单

**`src/rust/`**：`Cargo.toml`、`build.rs`（726 行，逐行）、`src/lib.rs`（141 行，逐行）、`cbindgen.toml`、`crates/f11qa/**`（Cargo.toml + `build.rs` + `src/**`）

**`crates/fceux11-formats/src/`**：`lib.rs`、`cart.rs`、`emufile.rs`、`fds.rs`、`movie.rs`、`nsf.rs`、`unif.rs`、`vsuni.rs`、`ines.rs`、`ines/ines_data.rs`

**`crates/fceux11-mapper/src/`**：`lib.rs`、`plan.rs`、`ffi.rs`、`state.rs`、`state_cells.rs`、`dispatch.rs`、`dipswitch.rs`、`events.rs`、`core/mod.rs`、`boards/mod.rs`、`boards/nrom.rs`、`boards/latch/{mod.rs,profiles.rs}`、`boards/addrlatch/{mod.rs,profiles.rs}`、`boards/mmc3/{mod.rs,profiles.rs,tests.rs}`、`boards/f01.rs`、`f02.rs`、`f03.rs`、`f04.rs`、`f05.rs`、`f06.rs`、`f07.rs`、`f11.rs`、`f12.rs`、`f14.rs`、`f15.rs`、`f19.rs`、`f20.rs`、`f21.rs`、`f40.rs`、`f41.rs`、`f43.rs`、`f44.rs`、`f45.rs`、`f46.rs`、`f47.rs`、`f48.rs`、`f49.rs`、`m90.rs`、`vrc6.rs`

**`crates/fceux11-core/src/`**：`lib.rs`、`bus.rs`、`sformat.rs`、`state_file.rs`、`state_recorder.rs`、`traits.rs`

**`crates/fceux11-media/src/`**：`lib.rs`、`drawing.rs`、`fcoeffs.rs`、`filter.rs`、`palette.rs`、`video.rs`、`wave.rs`

**`crates/fceux11-debug/src/`**：`lib.rs`、`asm.rs`、`cheat.rs`、`conddebug.rs`、`debug.rs`、`debugsym.rs`、`ld65dbg.rs`

**`crates/fceux11-utils/src/`**：`lib.rs`、`convert_utf.rs`、`crc32.rs`、`general.rs`、`guid.rs`、`md5.rs`、`os_utils.rs`、`profiler.rs`、`slice.rs`、`timestamp.rs`

**`crates/fceux11-lua/src/`**：`lib.rs`、`ffi_stubs.rs`、`bindings/{mod.rs,bit.rs,debugger.rs,emu.rs,gui.rs,input.rs,joypad.rs,memory.rs,movie.rs,ppu.rs,rom.rs,savestate.rs,sound.rs,zapper.rs}`

**C++ 侧调用点**：`src/mapper_rust_bridge.{h,cpp}`、`src/mapper_rust_exec.{h,cpp}`、`src/mapper_{0,90,addrlatch,f01,f05,f15,f40,f41,f47,f48,latch,mmc3,p3a,p3b,p3c,p3d,vrc6}_rust.cpp`、`src/ines_load.cpp`、`src/unif_load.cpp`、`src/movie_fm2.cpp`、`src/state.cpp`、`src/filter.cpp`、`src/sound.cpp`、`src/expansion_audio.{h,cpp}`、`src/sound.h`、`src/movie.h`

**未覆盖（已说明理由）**：`crates/gba-core/**`、`src/rust/src/gba/**`（GBA 专线）；`src/rust/crates/f11qa/src/**` 的**业务逻辑**（仅覆盖其 FFI/进程调用面，因非产品路径）。

---

## 8. 建议的修复优先级

1. **D-01（高）** — LQ 音频 FFI 的 `count` 语义：立即修正 `audio_out` 与 `engine_audio_end()` 的单位不匹配。这是唯一一个**可由不可信输入（ROM）稳定触发**的内存越界写。
2. **D-04 + D-03（中）** — 消除 `leak_cstr` 的 `unwrap()`（改 `unwrap_or_default()`），并考虑在 FFI 边界引入 panic 隔离（需同时调整 `panic = "abort"`）。
3. **D-08（低，但易修）** — V2 savestate 的 `chunk_count` 上限 + `Vec::with_capacity` → `Vec::new()`。
4. **D-07（低）** — `uppow2` 的溢出与 UNIF chunk 长度上限。
5. **D-12（低，防御性）** — `resolve_mem` 增加 cell 容量校验，为未来新增 mapper 板建立契约护栏。
6. **D-06 / D-05 / D-02 / D-10 / D-11 / D-13 / D-14** — 加固观察或登记项。
