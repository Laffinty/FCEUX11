# FCEUX11 — mapper 全量 Rust 迁移 · P2 · 分水岭试点收口（90 / vrc6 / mmc5）

> **状态：P2 完成（r1）· mapper 90（含 TEK90）与 vrc6（mapper 24）已迁 Rust 后端 · ABI rev 7（加性 1 个音频时钟入口）· mmc5 按 Q1 登记不迁 · 未改版本号**
> 计划主线：`docs/plans/FCEUX11-mapper全量Rust迁移-构建计划-2026-12-26.md`（r16）
> 前序：P1-0..P1-5（r6–r12）· S1+S2 / P2-0（r14）· D1/D2/D3 裁决（r15）· CI #250 绿
> 记录日期：2026-12-27

---

## 〇、结论

1. **P2 出口四类能力（可表达性）结论**：
   - **C1 CPU tick**：可表达且已落地（90 的 `CPUWrap`、vrc6 的 `VRC6IRQHook` 均接入 rev 6 `tick` 入口；G13 源扫描守卫通过）。**性能实测（阻塞项）**：mapper 90 最坏路径（IRQ 使能计数）微基准 **8.0–8.6 ns/call**（裸）/ **8.56–8.58 ns/call**（桥），按 9927 instr/frame 估算 ≈ **85 µs ≈ 0.51%**（16.64 ms 帧）< 2% 阻塞线（≈33 ns/call）。⚠️ 初版 34.18/37.21 ns 略超预算，经等价局部变量提升优化后达标（见 §一.4）。
   - **C2 扩展音频**：可表达且已落地（vrc6 LQ/HQ 合成完全迁入 Rust；**ABI rev 7 加性新增 1 个只读时钟入口** `fceux11_mapper_audio_set_clock`）；LQ/HQ `vrc6a` 金标逐字节通过。
   - **C3 全地址 PPU 事件 + hook2**：可表达且已落地（90 的 `M90PPU` → `EVENT_PPU_FULL`，`SLWrap` → `EVENT_SCANLINE2`）。
   - **C4 运行期 chip / 大状态**：**mmc5 不可表达**（GAP-M1/M2/M3），按 Q1 显式登记不迁（已写计划 §八 第 9 项与 CHANGELOG Known limitations）；其余 C4 面（op 22/23 SetupPrg/ChrMapping、CheatRam 扩 cell）已在 P1-4 备好。
2. **迁移落地**：mapper 90（iNES 90 + UNIF TEK90 共享 `Mapper90_Init`）与 mapper 24（VRC6）走 Rust 后端；**mapper 209/211 与 mapper 26 保留 legacy**（无锚 / 范围外，原文件静态与函数未动）；`mapper_byte_diff` 176 案、四族指纹、LQ/HQ 音频金标、savestate 金标**全部零漂移**。
3. **ABI rev 7（加性）**：仅新增 1 个只读时钟入口（`fceux11_mapper_audio_set_clock(ctx, soundtsinc, nesincsize)`，null ctx → -1）；rev 6 的 7 个签名 / 2 个事件 kind / 全部 `#[repr(C)]` 布局逐字不变；三处旧版号断言同步（`mapper_abi_v6_test` / `mapper_reset_phase_test` / `mapper_p1_framework_test`）。
4. **锚**：新增 `tests/fixtures/golden_mapper90_fingerprint.txt`（**legacy 先捕获后迁移**，124 步覆盖 90 的全部写窗口/映射/IRQ 三路径/reset/18 chunk；legacy 与 Rust 逐字一致，门禁 `mapper90_fingerprint_test`）；vrc6 使用既有 `golden_wav{,_hq}/vrc6a.*`、savestate 金标、`golden_mapper/vrc6.bin`（28B body）；TEK90 新增 UNIF 冒烟 `mapper90_unif_test`。
5. **门禁（合并后主树实测）**：构建 EXIT=0 · `ctest -LE perf` **80/80**（P1 收口 77 + `mapper90_fingerprint_test` + `mapper90_unif_test` + `mapper_vrc6_rust_test`）· mapper crate **239/0** · formats **171/0** · f11qa **185 + 15 / 0** · license **684/58** · `gen_unif_board_codes.py --check`（158 名 / **64** Rust / 0 漂移）· 审计脚本 `--self-test` 6/6（参照表已 rebase，见 §四）。
6. **变异体**：P2 新增共 **17 条**（90：9；vrc6+rev7：8），全部实跑闭合（注入→红→还原→绿）。

---

## 一、P2-1 · mapper 90 试点（agent/p2-m90：`6df2936` + `1331538`）

### 1.1 锚先行（`6df2936`）
- `tests/f11qa/boards/mapper90_probe.h` + `mapper90_fingerprint_test.cpp` + `tests/fixtures/golden_mapper90_fingerprint.txt`：**先在 legacy 后端捕获**（125/0 步），再迁移；迁移后同门禁在 Rust 后端逐字一致（125/0）。
- 覆盖面：`$5000-$5FFF` mul/regie/tekker 读写；`$8000-$8FF0` prgb + `tekprom` mode 0..7/bit7/bankmode；`$9000/$A000` chrlow/chrhigh + `tekvrom` 8K/4K/2K/1K/256K 分支；`$B000` names 16 位合并 + `mira` 4 种 mirror；`$D000-$D5FF` tkcom 写；`$C000` IRQ 8 case + XOR；CPU tick 上/下计数 + 8/3-bit 预分频；hook2 `SLWrap`；`M90PPU`（`lastread` 同址不计数）；reset `togglie` 4 循环；`M90Restore`；18 个 `Tek_StateRegs` chunk 顺序/长度/字节；20 个 PRG 页 + 8 个 CHR 页 + 4 NT 页 + `PPUNTARAM` + IRQ 电平读回。

### 1.2 迁移（`1331538`）
- Rust 新族 `boards/m90`（`owns = board == 90`；21 条模块单测）；`MapperSpec` 现有字段传 CHR 尺寸计算 `CHRmask1`；18 cells 与 legacy SFORMAT 顺序一致（`CHRL` 暴露 4 字节 / 容量 8；`NMS0..3` 在 x64 LE 上为小端字节，见 §三.3 更正）；`tick`=CPUWrap（G13 纯）；`event` kind 3=`M90PPU`、kind 4=`SLWrap`；`reset`=`togglie`；`resync`=`M90Restore`；`power`=handler 安装（8 写 + 读 M90TekRead + CartBR）+ 初值 + tekprom+tekvrom（不调 mira）。
- C++ 新桥 `src/mapper_90_rust.{h,cpp}`：`fceu11::M90RustInit(info, 90)`；handler id **102..=111**（8 写 + 110 保留 + 111 读 M90TekRead）；hooks（`install_ppu` / `install_hb2` / `set_map_irq_hook` thunk）；`Mapper90_Init` 改蹦床；`Mapper209_Init`/`Mapper211_Init` 原样留 legacy。
- TEK90（UNIF）共享 `Mapper90_Init` 随 90 走 Rust，新增 `mapper90_unif_test` 冒烟（12/0）；计数同步：formats `unif.rs` TEK90→90（64 Rust / 94 legacy）、`mapper_unif_table_test`（matched 42）。

### 1.3 变异体（9/9 闭合）

| # | 注入点 | 预期红点 | 实跑 |
|---|---|---|---|
| M0 | 恢复 legacy `Mapper90_Init` 并改 legacy `mira` case0 `MI_V→MI_H` | `mapper90_fingerprint_test`（锚敏感性） | RED-OK → GREEN-OK |
| M1 | `m90.rs` `mira` case0 `MI_V→MI_H` | `mapper90_fingerprint_test` | RED-OK → GREEN-OK |
| M2 | tick 3-bit 预分频掩码 `0x7→0x3` | cargo m90 tick 单测 | RED-OK → GREEN-OK |
| M3 | event kind3 `lastread != a` → `==` | cargo event 单测 | RED-OK → GREEN-OK |
| M4 | event kind4 `SLWrap` 8 次→7 次 | cargo event 单测 | RED-OK → GREEN-OK |
| M5 | power plan `$D000-$D5FF` 装成 IRQ handler id | cargo power plan 单测 | RED-OK → GREEN-OK |
| M6 | reset tekker 加 `0x40→0x20` | cargo reset 单测 | RED-OK → GREEN-OK |
| M7 | cells CHRL 暴露长度 `4→8` | cargo cells 单测 | RED-OK → GREEN-OK |
| M8 | names 字节序 `LE→BE` | cargo names 单测 | RED-OK → GREEN-OK |

### 1.4 tick 性能实测（阻塞项）
- 工具：`fceux11_bench_mapper_tick.exe 20000000 90`（新增可选 board 参数；IRQMode=0x40 使能 CPU 周期计数为最坏路径）。
- 初版：raw **34.18 ns/call** / bridge **37.21 ns/call**（> ≈33 ns/call 预算 → 按 kill criterion 标红，未直接收口）。
- 等价局部变量提升后：raw **8.02–8.48 ns/call** / bridge **8.56–8.58 ns/call**；按 9927 instr/frame ⇒ ≈ **85 µs ≈ 0.51%**（16.64 ms 帧）远低于 2% 预算。
- 口径：最坏路径微基准（非整帧百分比实测）；读数已如实标注。

---

## 二、P2-2 · vrc6（mapper 24）试点 + ABI rev 7（agent/p2-vrc6：`04af72e`）

### 2.1 rev 7 加性面
- 新入口 `fceux11_mapper_audio_set_clock(MapperCtx*, uint32_t soundtsinc, int32_t nesincsize) -> int32_t`（null ctx → `NullPointer`=-1；成功 0；只写 board 时钟字段，无 buffer/回调/plan）；`ABI_REVISION` 6→7；`src/rust/build.rs` 手写常量 7；生成头原型/常量锁测试；调用点白名单：rev6 7 个入口仍各 1 处（桥内 `audio_fill_lq/hq` 共用）、rev7 时钟入口 2 处（均在桥）。
- 顺序陷阱已落对：`SetSoundVariables` 先 `FCEU11_ExpRegionChanged` 后算 `soundtsinc/nesincsize`（`sound.cpp:1749-1762`）⇒ adapter 在**每次 fill/hi_fill 前**同步时钟，而不是在 `region_changed()`。
- **HQ 域修正**（P1-2 误读更正）：`hi_fill()` 的 count 改为 `SOUNDTS`（WaveHi cycle 域），LQ `fill()` 仍传 `engine_audio_end()`（16.16 end）；Rust LQ 帧末置 `cvbc = end & 0xF` 复刻 legacy `fill(count)` 残差语义。
- 写后 flush：音频板写 thunk 在 raw `A∈[$9000,$B002]` 且 masked 命中声音寄存器时调用 `audio_flush_after_write`（`SndRate==0` no-op；按 `FSettings.soundq` 选 LQ/HQ）复刻 legacy `run_sfun`（该次 fill 刷全 3 声道、保留 `cvbc=end`；寄存器未变声道分段等价）。

### 2.2 vrc6（mapper 24）
- Rust 新族 `boards/vrc6.rs`（`owns = board == 24`；14 条模块单测/锁）：11 cells（顺序 `PSG1(8), PSG2(4), PRG(2), CHR(8), MIRR(1), IRQA, IRQD, IRQL, IRQC(4), CYCC(4), IRQM(1)`）；`Sync` 用 op 3/1/5×8/8；写 handler（id **112**）逐条照 `VRC6Write+VRC6SW`；`IrqEnd` op 21；`tick`=VRC6IRQHook（G13 纯）；LQ/HQ 三声道合成（`do_sqv/do_sawv/do_sqv_hq/do_sawv_hq` 精确移植）；`hi_sync`/`region_changed`/`kill`/`audio_set_clock`；电源不发行 op 13（WRAMSIZE=0）；28B legacy body 快照。
- C++ 新桥 `src/mapper_vrc6_rust.{h,cpp}` + `Vrc6RustCart`（`on_power`/`on_close` 清 IRQ hook/`install_expansion_audio` 装 `RustExpansionAudio`/`save_mapper_state`=28B Rust 快照）；`Mapper24_Init` 改蹦床 + `kVrc6Register24` 工厂换 `Vrc6RustCart`；`Mapper26_Init`/`Vrc6Cart`/legacy 全部原样留 26。
- 新门禁 `mapper_vrc6_rust_test`（28B 金标 body、11 chunk 顺序、handler、寄存器写、IRQ tick、adapter 安装、mapper 26 冒烟）。

### 2.3 变异体（8/8 闭合）

| # | 注入点 | 预期红点 | 实跑 |
|---|---|---|---|
| M1 | rev7 入口 null ctx 返回 0 | rev7 null-ctx 单测 | 红（`the_rev7_clock_entry_is_wired_and_rejects_a_null_context`） |
| M2 | `audio_fill_hq` count 改回 `engine_audio_end()` | `apu_wav_hq_diff_test` vrc6a | 红（offset 44 不匹配，5/6） |
| M3 | 去掉写后 `audio_flush_after_write` | `apu_wav_diff_test` vrc6a | 红（offset 44 不匹配，5/6） |
| M4 | tick IRQ wrap mask `0x100→0x200` | tick 单测 | 红 |
| M5 | `Sync` 少发 1 个 `setchr1` | power plan 单测 | 红 |
| M6 | cells 顺序 `PSG2/PRG` 对调 | cells 顺序单测 | 红 |
| M7 | snapshot `is26=1` | 28B body 单测 | 红 |
| M8 | LQ amp `>>4→>>3` | LQ 公式单测 | 红（out[1]=5760 vs 2880） |

---

## 三、集成合并与更正

1. **合并**：`agent/p2-m90` fast-forward（`1331538`）→ `agent/p2-vrc6` 合并提交 `c801c19`；五处共享文件冲突已手工合并（`src/CMakeLists.txt` 两桥并列、`exec.cpp` 102..111+112 static_assert、`build.rs` 定义、`plan.rs` 常量表锁、`dispatch.rs` 六族表/守则/测试）。合并后主树全源重编 + 全部门禁重跑（§〇.5）。
2. **P2-0 §三 更正**：90 的 `NMS0..3` 在 legacy x64 LE 构建下 savestate 字节是**小端**（`FCEUSTATE_RLSB` 只在大端构建翻转；实测 `NMS0:3412` 对应 names[0]=0x1234）；Rust cell 以小端对齐 legacy 逐字一致（若未来大端构建需另行处理）。
3. **legacy 进程级 quirk**：vrc6 的 `state_registered_` 只首次注册 PSG chunk → Rust 改为每次 create 注册 11 cells（首次布局逐字一致、golden 通过；属修复）。90 的未重置静态（IRQ*/CLTC/lastread）跨载持久差异已登记（单次装载内指纹逐字一致）。
4. **审计脚本参照表 rebase**：迁移后 live 面计数变化（ines_rust 94→**96**、ines_legacy 141→**139**、unif_rust 63→**64**、unif_legacy 95→**94**、init_total 340→**341**、init_rust 127→**130**、init_legacy 213→**211**、registered_legacy_init 200→**198**；legacy 文件数 141 / 行数 22562 不变——90.cpp/vrc6.cpp 仍承载 legacy 209/211 与 26）；`scripts/mapper_audit/mapper_legacy_audit.py` 的 `PLAN_BASELINE` 已 rebase（注释注明 P0 r3 历史数仍在 P0 交付件），`RUST_IMPL_FILES` 增 `mapper_90_rust.cpp` / `mapper_vrc6_rust.cpp`，`--self-test` 6/6 绿。

---

## 四、验证读数（合并后主树实测）

| 门禁 | 读数 |
|---|---|
| 构建（Release） | **EXIT=0** |
| `ctest -LE perf` | **80 / 80**（P1 收口 77 + `mapper90_fingerprint_test` + `mapper90_unif_test` + `mapper_vrc6_rust_test`） |
| `cargo test -p fceux11-mapper --lib` | **239 / 0**（P1 收口 210 → P2 合计 +29：m90 15 + vrc6 14） |
| `cargo test -p fceux11-formats --lib` | **171 / 0** |
| `cargo test -p f11qa` | **185 / 0**（lib）+ **15 / 0**（集成） |
| `mapper_byte_diff_rust_smoke`（176 案） | 零漂移（含 `mapper90`、`vrc6`、`vrc6var26`） |
| 音频金标 LQ / HQ（vrc6a） | 逐字节通过 |
| `golden_savestate_test` / `savestate_regression` | 全绿 |
| `gen_unif_board_codes.py --check` | 158 names / rust-covered **64** / mismatches **0** |
| `mapper_legacy_audit.py --self-test` | 6 / 6 绿（参照表已 rebase） |
| 许可证头 | **684 / 58** EXIT=0 |
| 变异体（P2 新增） | **17 / 17** 闭合（90：9 · vrc6+rev7：8） |
| tick 性能（90 最坏路径微基准） | raw **8.0–8.6** / bridge **8.56–8.58 ns/call**；≈0.51% 帧预算（< 2% 阻塞线） |

---

## 五、遗留 / 后续

| 项 | 留给谁 | 备注 |
|---|---|---|
| mapper 209/211\|mapper 26 仍 legacy | P3 | 无锚（209/211）/ 范围外（26）；先补锚再整族收口（Q4）；90.cpp/vrc6.cpp 保留 legacy body |
| 「不迁」登记 | Q1 ②③ | mmc5 证据已在 P2-0 §五 + 计划 §八 9 + CHANGELOG Known limitations；待业主在 P3 前逐条确认 |
| tick 整帧实测 | P3 首批 | 目前为最坏路径微基准（0.51% 估算）；P3 每批按 Q6 预算复核 |
| rev 7 冻结件 | 已完成 | rev6 七签名/布局未动；rev7 仅 1 个只读时钟入口 |
| CI | 待跑 | 推送后 F11QA 新 run（约 40–55 min） |

---

## 六、变更记录

| 轮次 | 日期 | 内容 |
|---|---|---|
| **r1** | **2026-12-27** | **P2 试点收口完成（90 / vrc6 / mmc5）**：并行 2 worker（W1 mapper 90 `6df2936`+`1331538`；W2 vrc6+rev7 `04af72e`）→ 合并 `c801c19`。① 90：legacy 先捕获的 124 步冻结指纹（`golden_mapper90_fingerprint.txt`），Rust 板 + 桥（handler id 102..111）+ tick/hook2/全地址 PPU/reset + 18 cells，TEK90 随行 UNIF 冒烟；tick 微基测 8.0–8.6 ns/call（初版 34.18 超预算→等价优化达标）；② vrc6(mapper 24)：rev 7 加性时钟入口 + adapter HQ `SOUNDTS` 域修正 + 写后 flush + Rust 板（11 cells / 28B 快照 / LQ·HQ 合成 / handler 112）；LQ/HQ `vrc6a` 金标逐字节过；`Mapper26` 留 legacy；③ `dispatch.rs` 六族表（nrom/datalatch/addrlatch/mmc3/m90/vrc6）；④ 合并冲突 5 文件手工解；审计脚本 PLAN_BASELINE rebase（self-test 6/6）；⑤ 验证：构建 EXIT=0 · ctest **80/80** · mapper **239/0** · formats **171/0** · f11qa **185+15/0** · license **684/58** · 176 案零漂移 · 金标零漂移；变异体 17/17；⑥ mmc5 登记不迁（已写 CHANGELOG/§八）。**未改版本号。** |
