# P3-2B-D 交付文档（origF03 已迁移 · origF04 阻塞）

> 角色：Worker（P3 第 2 批 · 迁移，D 组：origF03 / origF04）
> 工作树：`build/wt-p3d`（detached worktree，基于 `81a4f9f`，无分支）
> 稳定键：`origF03`（当前生成器 F02：8 个 UNIF-only 板 617..624）已迁移；`origF04`（当前生成器 F03：5 个 UNIF-only 板）**阻塞，未迁移**
> 提交：单提交（origF03 迁移 + 本交付文档）；origF04 因缺少 op kind 27（2KiB PRG）按协议 §3.1 停手回报
> 依据：协议 r4/r6（§2.3 op 发放规则、§四 交付物）+ 第 2 批迁移基线（§3.1 资源红线、§3.3 UNIF 落表由集成者执行）

---

## 一、结论摘要

- **origF03（8 板）全部迁移到 Rust 后端**：`80013-B(617) / AX5705(618) / BB(619) / BS-5(620) / EH8813A(621) / GS-2004(622) / GS-2013(623) / HP898F(624)`。
  - 锚 `golden_origF03_fingerprint.txt`（8 board / **189 步**）只读比对通过、**未重捕获**（`mapper_p3d_anchor_test` Passed 393 / Failed 0；七族全部 0 mismatches）。
  - 变异体 **5/5 闭合**（注入→红→还原→绿，无残留）。
- **origF04（5 板）未迁移**：`ks7031.cpp / ks7057.cpp / le05.cpp` 需要 2KiB PRG 映射（`setprg2` / `setprg2r`），而既有 op kind 只有 1..26，最小 PRG 粒度是 4KiB（`SetPrg4r=19`），执行器也没有 `setprg2` 分支 ⇒ 需要新 op kind **27**。按协议不得自行新增 op kind，已停手；最小请求见 §八。
- 未建分支、未 push、未触碰主树/其它 worktree、未改版本号 / CHANGELOG / AGENTS / 主计划 / P3 协议 / 迁移基线、未重捕获 golden、未造 `.unf` 夹具。

---

## 二、需求与资源占用

| 项 | 值 | 说明 |
|---|---|---|
| 新 op kind | **origF03：无**（只用既有 1..26）· **origF04：需 27（未发放）** | F03 只用 SetPrg8/8r/16/16r/32/32r、SetChr1/2/8、SetMirror、InstallRead/InstallWrite；F04 需要 2KiB PRG op（见 §八） |
| handler id（预分配 155..163，原样使用，无自行分配） | 155 80013B_WRITE · 156 AX5705_WRITE · 157 BB_WRITE · 158 BS5_WRITE · 159 EH8813A_WRITE · 160 EH8813A_READ · 161 GS2004_WRITE · 162 GS2013_WRITE · 163 HP898F_WRITE | C 宏 `FCEUX11_MAPPER_HANDLER_P3_F03_*`；读统一 CartBR id 0（EH8813A 另有读 thunk id 160） |
| UNIF sentinel 板码（预分配 600..629，F03 用 617..624） | 80013-B=617 · AX5705=618 · BB=619 · BS-5=620 · EH8813A=621 · GS-2004=622 · GS-2013=623 · HP898F=624 | 按协议 §3.3 **未提交 `unif.rs` 改动**；本地临时落表内容见 §七 |
| 待分配 F04 资源（未使用） | handler 164..168；sentinel KS7016=625 · KS7031=626 · KS7057=627 · LE05=628 · T-262=629 | 等 op 27 裁决 |
| byte-diff case | 无新增 | 走族级冻结指纹 golden |
| A1 名单 | 不改（8 个 UNIF-only Init 均未在 registry 注册，保持 `unregistered_covered`） | — |
| 新测试 | `tests/f11qa/boards/mapper_p3d_migration_test.cpp`（ctest `mapper_p3d_migration_test`；直接 Rust mapper C ABI：create/cells/power/write/reset/resync/snapshot，**293 断言**） | ctest 总数 93（`-LE perf`，baseline 92 + 本测试） |
| Rust 单测 | `boards/f03.rs` 内 8 条（owns/BadSpec/cells/power/write/reset/resync/snapshot）+ `plan.rs` 冻结测试 1 条 + `lib.rs` 守卫 1 条（+ dispatch 家族表自动测试） | `cargo test -p fceux11-mapper --lib` 340 → **353** |
| 交付文档 | `docs/plans/agent/P3-2B-D.md` | 本文件 |

---

## 三、锚来源（legacy 捕获，禁止重捕获）

- `tests/fixtures/golden_origF03_fingerprint.txt`（8 board，**189 步**）：P3-2A 从 legacy 捕获，本次**只读比对、未重捕获**、未改 fixture。
- `tests/fixtures/golden_origF04_fingerprint.txt`（5 board，105 步）：未动（origF04 阻塞）。
- `mapper_p3d_anchor_test` 实测：`origF03: 189 steps, 0 mismatches`（其余六族亦 0 mismatches；`Passed: 393 / Failed: 0`）。

---

## 四、迁移说明

### Rust 状态机 `src/rust/crates/fceux11-mapper/src/boards/f03.rs`（新，1133 行）

- `F03`：单一族模块，`kind_for(board)` / `owns_board(board)` 只认 617..624；未知 board → `BadSpec`。
- 每板 cells 顺序 / tag / 长度逐字 legacy `StateRegs`（**dead legacy statics 不保存**）：
  - 617 `BREG(1), RREG(1), RMODE(1)`（legacy `mirror` 死变量不存）
  - 618 `IRQC(1), IRQA(1), PRG(2), CHR(8), MIRR(1)`
  - 619 `REG(1), CHR(1)`
  - 620 `PREG(4), CREG(4)`（`dip_switch` 仅运行期、legacy 不存）
  - 621 `ADRL(2 LE), DATL(1), HWMO(1)`
  - 622/623 `REGS(1), MIRR(1)`（`mirr` 死变量不存）
  - 624 `REGS(2)`
- 逐板行为（与 legacy 逐字一致，由锚指纹复证）：
  - **80013-B**：写 `reg=(A>>13)&3`；`reg==0` 写 BREG，否则 RREG+RMODE；Sync：`SetChr8(0)`、`mode&2 ? SetPrg16r(0,0x8000,(bios&0xF)|(rom&0x70)) : SetPrg16r(1,0x8000,bios&3)`、`SetPrg16r(0,0xC000,rom&0x7F)`、`SetMirror(((bios>>4)&1)^1)`；Power 清零 + Sync + 装 Read(CartBR)/Write(155)，Reset 清零+Sync，Resync=Sync。
  - **AX5705**：写 `A & 0xF00F` 19 个 case（PRG 字节置换 `((V&2)<<2)|((V&8)>>2)|(V&5)`，CHR 低/高半字节及 bit swap `(((V&4)>>1)|((V&2)<<1)|(V&0x09))<<4`，mirror=`V&1`）；**无 case 也 Sync**；Sync：SetPrg8 4 条（`0xC000`=`!1u32`、`0xE000`=`!0u32`）+ 8×SetChr1 + SetMirror(`mirr^1`)；Power=Sync+装 handler，无 Reset（ABI reset 空 plan、不改 state），Resync=Sync。
  - **BB**：Power `chr=0, reg=~0` + Sync（SetPrg8(0x6000,reg&3)、SetPrg32(0x8000,~0)、SetChr8(chr&3)）+ Read(CartBR 6000-7FFF 与 8000-FFFF)/Write(157)；写 `(A&0x9000)==0x8000` ⇒ `reg=chr=V`，否则 `chr=V&1`；无 Reset。
  - **BS-5**：Power `dip=0, PREG=~0×4` + Sync（4×SetPrg8 0x8000..0xE000、4×SetChr2 0x0000..0x1800、SetMirror(MI_V=1)）；写 `A&0xF000`：0x8000→CREG[bank_sel]=A&0x1F，0xA000→当 `A & (1<<(dip+4))` 非零才 PREG[bank_sel]=A&0x0F；Reset `dip=(dip+1)&3; PREG=~0; Sync`。
  - **EH8813A**：写仅当 `latch&0x100==0` 时 `latch=A&0x1FF, datalatch=V&0xF`；Sync：`latch&0x80` ⇒ 2×SetPrg16(`latch&7`) 否则 SetPrg32(`(latch&7)>>1`)；SetChr8(datalatch)、SetMirror(MI_V)；Power=装的读 handler **160** + 写 handler **159**；Reset `latch=0, datalatch=0, hw_mode=(hw_mode+1)&0xF` + Sync。
  - **GS-2004**：Sync `SetPrg8r(1,0x6000,0)` + `SetPrg32(0x8000,reg)` + `SetChr8(0)`；Power `reg=~0` + Sync + Read(CartBR 6000-7FFF / 8000-FFFF)/Write(161)；**Reset 仅 `reg=~0`，不 Sync**（空 plan）。
  - **GS-2013**：Sync `SetPrg8r(0,0x6000,!0u32)` + `SetPrg32r((reg&8)>>3,0x8000,reg)` + `SetChr8(0)`；Power `reg=~0` + Sync + handler 162；**Reset 仅 `reg=~0`，不 Sync**。
  - **HP898F**：Sync chr/prg/dec/mask 逐字 legacy（`SetChr8(chr & !mask)`、`SetPrg16(0x8000,prg&!dec)`、`SetPrg16(0xC000,prg|dec)`、`SetMirror(regs[1]>>7)`）；写门控 `(A&0x6000)==0x6000`，索引 `(A&4)>>2`；Power/Reset 清零 + Sync + Read(CartBR 8000-FFFF)/Write(163 on 0x6000-0xFFFF)。
- 每板 `has_reset()`：617/620/621/622/623/624 为真，618/619 为假（bridge 据此设 `info->Reset`）。
- snapshot：16 字节 StrategyA body（`encode_snapshot(mapper_number, mirror, wram_size_hdr, bat_wram_hdr)`）。

### C++ 桥 `src/mapper_p3d_rust.{h,cpp}`（新；唯一 C-ABI 调用点；GPL 头 + CRLF）

- `fceu11::P3DRustInit(info, board)`：`mapper_bridge::release` → `make_spec(board, info)` → `create_context` → `register_cells`；board 621 绑定 `ADRL/HWMO` cell 指针；`info->Power=P3DRustPower`；`board_has_reset(board)` 决定 `info->Reset=P3DRustReset`；恒设 `GameStateRestore=P3DRustStateRestore`（8 板 legacy 均设 StateRestore）。
- `kReads`：handler 160 → `P3DRustEh8813aRead`（`uint8_t(uint32_t)`；`latch&0x40` 时 `A=(A&0xFFF0)+hw_mode` 后 `CartBR(A)`）。
- `kWrites`：8 条写 thunk（155/156/157/158/159/161/162/163）→ `forward_write` → `fceux11_mapper_write(g_state.ctx, A, V, 0, &g_plan)` → `apply_plan`。
- 8 个 legacy 文件裁剪为 trampoline（保留 GPL 头/既有注释）：`80013-B.cpp / ax5705.cpp / bb.cpp / bs-5.cpp / eh8813a.cpp / gs-2004.cpp / gs-2013.cpp / hp898f.cpp`，Init 只调 `fceu11::P3DRustInit(info, 617..624)`；未改 `unif_bmap.h` / 注册状态。

---

## 五、变异体（5/5 实跑闭合：注入→红→还原→绿，无残留）

Rust 腿基线：`cargo test -p fceux11-mapper --lib` **353 passed / 0 failed**。

| # | 注入点（`boards/f03.rs`） | 预期红点 | 实跑读数 |
|---|---|---|---|
| M1 | 80013-B 写地址解码 `let reg = ((addr >> 13) & 3) as u8;` → `>> 12` | 写分支 | 红：**352 passed / 1 failed**（`m80013b_power_write_reset_and_resync`），exit 101 → 还原 **353/0** |
| M2 | BS-5 cell tag `b"CREG\0"` → `b"CRGE\0"` | cells 顺序/tag | 红：**352 / 1**（`cells_are_the_legacy_state_regs_order_for_all_eight_boards`，board 620 tag 1），exit 101 → 还原 **353/0** |
| M3 | snapshot `self.spec.mapper_number` → `.wrapping_add(1)` | snapshot | 红：**352 / 1**（`snapshot_is_the_16_byte_strategy_a_body`），exit 101 → 还原 **353/0** |
| M4 | HP898F 写门控 `if (addr & 0x6000) == 0x6000` → `== 0` | 写/映射分支 | 红：**352 / 1**（`hp898f_power_write_and_reset`），exit 101 → 还原 **353/0** |
| M5 | 板码→Kind 映射 `BOARD_GS2004 => Some(Kind::Gs2004)` → `Kind::Gs2013` | 板码/映射分支 | 红：**352 / 1**（`gs2004_and_gs2013_reset_is_cell_only_without_sync`），exit 101 → 还原 **353/0** |

**等价变异体观察（不计入 5/5）**：尝试过 C++ 桥 `kWrites` 表把 handler 155 的 thunk 由 `P3DRust80013bWrite` 换成 `P3DRustAx5705Write`，重编后锚测试**仍绿**——因为所有写 thunk 都转同一个 `g_state.ctx`，写行为由 Rust 侧 `kind` 决定（handler id 只进日志）⇒ 该注入是等价变异体。桥的真实行为面由锚指纹（189 步）与迁移测试共同锁定；本轮未做需要 C++ 重链的桥变异（本机全量链接耗时极长），后续可在 CI 上补一条可观测桥变异（例如 EH8813A 读 thunk 的 `latch & 0x40` 条件）。

---

## 六、门禁读数

| 门禁 | 读数 |
|---|---|
| 全量构建（`cmake --build build/wt-p3d-build --parallel 6/8`，VS 18 + Ninja，Release） | **EXIT=0** |
| `ctest -LE perf` | **93/93 passed，0 failed**，354.74s，CTEST_EXIT=0（基线 92 + 新增 `mapper_p3d_migration_test`；含 `mapper_p3d_anchor_test` Passed 393/0、`mapper_p3d_migration_test` Passed 293/0、`mapper_unif_table_test` Passed、`mapper_load_test` Passed） |
| `cargo test -p fceux11-mapper --lib` | **353 passed / 0 failed**（基线 340；+f03 单测 8 + plan 冻结 1 + lib 守卫 1 + dispatch 家族测试） |
| `cargo test -p fceux11-formats --lib` | **171 passed / 0 failed**（在本地临时 `unif.rs` 行下；提交态为 67/91 原值亦 171/0） |
| `cargo test -p f11qa --lib` | **185 passed / 0 failed** |
| `scripts/license_headers/check.py` | scanned **700** / allowed **58** / OK，**EXIT=0** |
| `gen_unif_board_codes.py --check` | `checked 158 names, rust-covered 75, mismatches 0`，**EXIT=0**（本地临时 `unif.rs` 行下；提交态不含 unif.rs 行，集成者落表后复跑） |
| `mapper_p3d_anchor_test` | **Passed: 393 / Failed: 0 / RESULT: PASSED**；`origF03: 189 steps, 0 mismatches`（七族全 0 mismatches；golden 未重捕获） |
| `mapper_p3d_migration_test` | **Passed: 293 / Failed: 0 / RESULT: PASSED** |
| `mapper_unif_table_test` | ctest **Passed**（本地临时 `unif.rs` 行 + 临时计数下；提交态为原 `matched 45 / unregistered 22 / covered 67 / legacy 91` 通过） |
| `mapper_load_test` | ctest **Passed** |
| `mapper_legacy_audit.py --self-test` | **5/6**（仅 M6 对 PLAN_BASELINE 失败；按指示**未 rebase PLAN_BASELINE**，偏差见下） |
| 变异体 | **5 / 5** 闭合 |

**`mapper_legacy_audit.py --self-test` M6 偏差（参考，PLAN_BASELINE 未改）**：`unif_rust` 67→**75**（+8，含本地临时 unif 行）、`unif_legacy` 91→**83**（−8）、`init_rust` 155→**163**（+8）、`init_legacy` 186→**178**（−8）、`registered_legacy_init` 173→**165**（−8）、`legacy_files_registered` 118→**110**（−8）、`legacy_lines_registered` 20318→**19725**（−593）；`init_total` 341=341、`unregistered_legacy_init` 13=13。集成者合并统一 rebase。

---

## 七、UNIF 落表（本地临时改动，按协议 §3.3 **未提交**，由集成者落地）

按协议 §3.3「30 个新 sentinel 仍预留 600..629；不提前写 `unif.rs`；迁移时由集成者按顺序落 `unif.rs` 与 UNIF 门禁计数」，本提交**不含**下列改动；它们仅保留在 `build/wt-p3d` 工作树中作为本地未提交改动供门禁复跑：

1. `src/rust/crates/fceux11-formats/src/unif.rs`
   - L42：`pub const UNIF_RUST_BOARD_COUNT: usize = 67;` → `75`（注释 67/91 → 75/83）
   - 8 行 `board_code`（最终行号）：
     - `AX5705`（L180-184）`board_code: 618`
     - `BB`（L185-189）`board_code: 619`
     - `BS-5`（L190-194）`board_code: 620`
     - `GS-2004`（L290-294）`board_code: 622`
     - `GS-2013`（L295-299）`board_code: 623`
     - `EH8813A`（L795-799）`board_code: 621`
     - `HP898F`（L800-804）`board_code: 624`
     - `80013-B`（L825-829）`board_code: 617`
   - ⚠️ **必须同步改冻结测试** `test_board_table_counts_and_coverage_are_frozen`（同文件 L1353-1379）：`b.board_code <= 335` → `<= 629`（600..629 为本批预分配，超出旧 335 上界）；`assert_eq!(covered, 67)` → `75`、`assert_eq!(UNIF_BOARDS.len() - covered, 91)` → `83`（注释 66/92 → 75/83）。
2. `tests/f11qa/boards/mapper_unif_table_test.cpp`（L114-119 注释、L143-150 检查）：
   - `matched == 45 && unregistered_covered == 22` → **`22`→`30`**（`matched` 45 不变）
   - `covered == 67` → `75`；`legacy == 91` → `83`；提示文案与注释 67/91→75/83、22/66→30/75。

**F04 若获 op 27 后迁移**，还需追加 5 行并把计数再抬到 80/78：`KS7016=625`、`KS7031=626`、`KS7057=627`、`LE05=628`、`T-262=629`（UNIF_RUST_BOARD_COUNT 75→80、legacy 83→78、unregistered 30→35）。

---

## 八、阻塞：origF04 缺 op kind 27（2KiB PRG）

**证据**：
- `src/boards/ks7031.cpp:35-56`：20 条 `setprg2(0x6000/0x6800/.../0xF800, ...)`（每 2KiB 一页，且含非单调映射：`0x8000←15`, `0x8800←14`, ..., `0xF800←0`）。
- `src/boards/ks7057.cpp:35-42`：8 条 `setprg2(0x6000..0x9800, reg[4..7]/reg[0..3])`（另 `setprg8(0xA000, 0xd)`）。
- `src/boards/le05.cpp:34-37`：4 条 `setprg2r(0, 0xE000/0xE800/0xF000/0xF800, 0)`。
- 引擎语义：`src/cart.cpp:122-129` `setprg2(A,V)` 即 `setprg2r(0,A,V)`；`setprg2r(r,A,V)` 用 `prg_mask2[r]/prg_ptr[r]/prg_ram[r]` 写 2KiB 页。
- Rust 侧：`plan.rs` `OpKind` 只有 1..26，最小 PRG 粒度 `SetPrg4r=19`（无 `SetPrg2`/`SetPrg2r`）；`mapper_rust_exec.cpp` 无 `setprg2/setprg2r` 分支。
- 不可用既有 op 表达：2KiB 页偏移（0x6000/0x6800/0x7000/0x7800/.../0xF800）不是 4KiB 对齐；用 `SetPrg4r`/`SetPrg8r` 无法在 0x6800、0x7000 等地址落页，也无法表达 20 条交错 2KiB 映射；混用既有 ops 会在页粒度/窗口上改变 legacy 行为（锚会比较 `p=` 20 CPU pages 与 `x=` chip metadata）。
- F04 中不需要 op 27 的板：`ks7016.cpp`（只用 `setprg8/setprg8r/setchr8`）、`t-262.cpp`（`setchr8` 等）；但 `origF04` 是 5 板一稳定键（锚 105 步含 5 板），按协议不得拆族/自行加 op。

**最小请求（给父/集成者）**：发放 **op kind 27 `SetPrg2r`**（布局同 SetPrg8r：`aux` = chip `r`，`a` = CPU 地址，`b` = 2KiB bank 号）；执行器 case 直接 `setprg2r(static_cast<int>(op.aux), op.a, op.b)`（`setprg2` 用 `aux=0` 表达）。`plan.rs` / `src/rust/build.rs` 头部宏 / `mapper_rust_exec.cpp` static_assert 与 op 测试由发放方按既有 op 26 先例补。此 op 同时覆盖 worker C 的 `origF46`（`src/boards/malee.cpp:26` `setprg2r(0x10, 0x7000, 0)`、`:31` `setprg2r(1, 0x6000, 0)`）与 `103.cpp` 等既有 2KiB 用法面（仅新增 kind，不影响既有行为）。

**待父裁决**：(a) 是否发放 op 27？(b) 若发放，是否等 op 发放后整族 5 板一次迁（推荐，保稳定键 origF04 一提交）？

---

## 九、共享文件改动逐项 + 合并注意

| 文件 | 最小改动 | 合并注意 |
|---|---|---|
| `src/rust/crates/fceux11-mapper/src/boards/mod.rs` | +1 行 `pub mod f03;` | 追加 |
| `src/rust/crates/fceux11-mapper/src/dispatch.rs` | +import F03、`impl MapperBoard for F03`（power/write/reset/resync/state_len/snapshot/meta/cells_mut）、`create_f03`、`FAMILIES` 末尾 `f03` 行、测试名单 + `"f03"` | FAMILIES 为顺序表，追加末尾；其它族合并保持末尾追加并同步名字测试 |
| `src/rust/crates/fceux11-mapper/src/plan.rs` | +9 常量 `HANDLER_P3_F03_{80013B_WRITE=155, AX5705_WRITE=156, BB_WRITE=157, BS5_WRITE=158, EH8813A_WRITE=159, EH8813A_READ=160, GS2004_WRITE=161, GS2013_WRITE=162, HP898F_WRITE=163}`；header-sync 列表 +9；新冻结测试 `the_p3_f03_handler_ids_are_frozen_and_disjoint` | id 独占 155..163，不可复用；F04 预留 164..168 |
| `src/rust/build.rs` | +9 行 `#define FCEUX11_MAPPER_HANDLER_P3_F03_* 155..163` | 与 plan.rs 常量锁绑定 |
| `src/mapper_rust_exec.cpp` | +9 条 `static_assert`（155..163，与 plan.rs 生成头一致） | 无新 op switch |
| `src/rust/crates/fceux11-mapper/src/lib.rs` | C-ABI 调用名单 + `src/mapper_p3d_rust.cpp`、共享模板名单 + `src/mapper_p3d_rust.cpp`、新守卫测试 `orig_f03_boards_are_rust_backed`（8 个 Init 蹦床 + 桥 needle） | 名单为精确集合，合并按字母序并入 |
| `src/CMakeLists.txt` | `fceux11_core` 源列表 + `mapper_p3d_rust.cpp` | 改动会触发 CMake reconfigure ⇒ C++ 全量重编 |
| `tests/CMakeLists.txt` | 注册 `fceux11_mapper_p3d_migration_test`（含 `git_info_stub.cpp`）与 `add_test(NAME mapper_p3d_migration_test ...)` | 追加；ctest `-LE perf` 92 → 93 |
| `scripts/mapper_audit/mapper_legacy_audit.py` | `RUST_IMPL_FILES` + `src/mapper_p3d_rust.cpp`（**未改 PLAN_BASELINE**） | 集成者合并后统一 rebase |
| `src/boards/{80013-B,ax5705,bb,bs-5,eh8813a,gs-2004,gs-2013,hp898f}.cpp` | 裁剪 legacy 实现为 `fceu11::P3DRustInit(info, 617..624)` trampoline（保留 GPL 头/注释） | 族内独占；注册状态不变 |
| `src/mapper_p3d_rust.{h,cpp}` | 新桥（GPL 头 + CRLF） | 新增文件 |
| `src/rust/crates/fceux11-mapper/src/boards/f03.rs` | 新族模块（1133 行，纯状态机 + 8 单测） | 新增文件 |
| `tests/f11qa/boards/mapper_p3d_migration_test.cpp` | 新门禁测试（669 行，293 断言） | 新增文件 |
| `src/rust/crates/fceux11-formats/src/unif.rs`、`tests/f11qa/boards/mapper_unif_table_test.cpp` | **提交不含**（本地临时未提交，见 §七；由集成者落表） | 注意 `board_code <= 335` 上界需扩到 629 |
| `src/rust/crates/fceux11-formats/src/unif.rs` 之外的既有测试/金标、`tests/fixtures/golden_origF*`、`src/rust/.../ffi.rs`、`state_cells.rs`、`events.rs`、`mapper_rust_bridge.*`、`maps_cases/`、`tests.json`、A1 名单、`ines_bmap.h`、`unif_bmap.h`、版本号 / CHANGELOG / AGENTS / 计划文档 | **未改** | — |

---

## 十、Caveat / 未验证项

1. **origF04 未迁移**：仅交付 1 个迁移 commit（origF03）；第 2 个 commit 被 op 27 阻塞（§八）。没有伪造/降级 F04 锚，也没有新建分支或改其它族。
2. **桥/UNIF 类变异**：最终 5/5 均为 Rust 侧（写分支 M1/M4、cells M2、snapshot M3、板码→Kind M5）；C++ 桥的等量注入尝试（thunk 互换）被证明是等价变异体（所有写 thunk 共享 `g_state.ctx`），未计入；未做成本极高的 C++ 重链 UNIF 板码变异，建议后续在 CI 补。
3. **PLAN_BASELINE 未 rebase**（按要求）：`mapper_legacy_audit.py --self-test` 5/6，仅 M6 偏差（§六 列表）；集成者合并后统一处理。
4. **本地临时 UNIF 行**：`unif.rs`（8 行 + 计数 + 测试上界/计数）与 `mapper_unif_table_test.cpp` 的改动留在 `build/wt-p3d` 工作树**未提交**（§七）；提交态的 `gen_unif_board_codes.py --check` 会显示 8 条 mismatch（源已 Rust 而 unif.rs 仍 −1），须由集成者按 §3.3 落表后复跑。`mapper_unif_table_test` 在提交态仍按原 67/91 通过。
5. **全量重编成本**：`src/CMakeLists.txt` 与 `src/rust/build.rs` 改动触发 reconfigure + 生成头重写（`src/rust/fceux11_rust.h` 未跟踪）⇒ C++ 全量重编；本机并行有其它 worker 构建时链接很慢（多次 1700s 超时续跑后最终 BUILD_EXIT=0）。
6. **未验证项**：未跑 `-L perf` 性能测试、未跑 CI、未跑真实 GUI；未改版本号 / CHANGELOG / AGENTS / 主计划 / 协议 / 基线文档；未 push、未建分支、未触碰主树。
