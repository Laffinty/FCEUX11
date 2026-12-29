# P3-2B-D 交付文档（origF03 + origF04 全部迁移完成）

> 角色：Worker（P3 第 2 批 · 迁移，D 组：origF03 / origF04）
> 工作树：`build/wt-p3d`（detached worktree，基于 `81a4f9f`，无分支）
> 稳定键：`origF03`（当前生成器 F02：8 个 UNIF-only 板 617..624）+ `origF04`（当前生成器 F03：5 个 UNIF-only 板 625..629）——**13 板全部迁移到 Rust 后端**
> 提交：`c2ba5ca`（origF03 迁移）→ `4994564`（cherry-pick 集成者发放的 op 27 `SetPrg2r`，原 `fa6e37d`）→ 本提交（origF04 迁移 + 本组 UNIF 13 板行/计数 + 文档定稿）
> 依据：协议 r4/r6（§2.3 op 发放规则、§四 交付物）+ 第 2 批迁移基线的资源分配（handler 155..168、sentinel 617..629）

---

## 一、结论摘要

- **origF03（8 板）全部迁移**：`80013-B(617) / AX5705(618) / BB(619) / BS-5(620) / EH8813A(621) / GS-2004(622) / GS-2013(623) / HP898F(624)`（提交 `c2ba5ca`）。
- **origF04（5 板）全部迁移**：`KS7016(625) / KS7031(626) / KS7057(627) / LE05(628) / T-262(629)`（本提交）；使用集成者发放的加性 op **27 `SetPrg2r`**（`aux`=chip、`a`=CPU 地址、`b`=2KiB bank；`fa6e37d` → cherry-pick `4994564`，零冲突）。
- 两份 legacy 锚 `golden_origF03_fingerprint.txt`（189 步）/ `golden_origF04_fingerprint.txt`（105 步）**只读比对、未重捕获**：`mapper_p3d_anchor_test` = **Passed 393 / Failed 0**，`origF03: 189 steps, 0 mismatches`、`origF04: 105 steps, 0 mismatches`（其余五族亦 0 mismatches）。
- 变异体：**origF03 5/5 + origF04 6/6 闭合**（每条注入→红→还原→绿，无残留）。
- UNIF 落表**已随本提交提交**（父已放宽原「不提交 unif.rs」限制）：13 行板码 + 计数 **80 Rust / 78 legacy**，`gen_unif_board_codes.py --check` = `checked 158 names, rust-covered 80, mismatches 0`。
- 未建分支、未 push、未触碰主树/其它 worktree、未改版本号 / CHANGELOG / AGENTS / 主计划 / P3 协议 / 迁移基线（PLAN_BASELINE 未 rebase）、未重捕获 golden、未造 `.unf` 夹具、未新增 op kind / 自行分配 id。

---

## 二、需求与资源占用

| 项 | 值 | 说明 |
|---|---|---|
| 新 op kind | **op 27 `SetPrg2r`**（集成者发放；F04 使用，`aux=0` 表达 legacy `setprg2`） | F03 只用既有 1..26；F04 的 KS7031 / KS7057 / LE05 需要 2KiB PRG 页 |
| handler id（预分配 155..168，原样使用） | **F03**：155 80013B_WRITE · 156 AX5705_WRITE · 157 BB_WRITE · 158 BS5_WRITE · 159 EH8813A_WRITE · 160 EH8813A_READ · 161 GS2004_WRITE · 162 GS2013_WRITE · 163 HP898F_WRITE；**F04**：164 KS7016_WRITE · 165 KS7031_WRITE · 166 KS7057_WRITE · 167 LE05_WRITE · 168 T262_WRITE | C 宏 `FCEUX11_MAPPER_HANDLER_P3_F03_*` / `FCEUX11_MAPPER_HANDLER_P3_F04_*`；读统一 CartBR id 0（EH8813A 另有读 thunk id 160） |
| UNIF sentinel 板码（600..629 区间，本组 617..629） | 80013-B=617 · AX5705=618 · BB=619 · BS-5=620 · EH8813A=621 · GS-2004=622 · GS-2013=623 · HP898F=624 · KS7016=625 · KS7031=626 · KS7057=627 · LE05=628 · T-262=629 | **已提交** `unif.rs` 13 行 + 计数 80/78；见 §七 |
| byte-diff case | 无新增 | 走族级冻结指纹 golden |
| A1 名单 | 不改（13 个 UNIF-only Init 均未在 registry 注册，仍为 `unregistered_covered`） | — |
| 新测试 | `tests/f11qa/boards/mapper_p3d_migration_test.cpp`（ctest `mapper_p3d_migration_test`；直接 Rust mapper C ABI：create/cells/power/write/reset/resync/snapshot，**503 断言**，F03 293 + F04 210） | ctest 总数 94（`-LE perf`，含 op27 发放方 `mapper_op_prg2r_test`；F03 时为 93） |
| Rust 单测 | `boards/f03.rs` 8 条 + `boards/f04.rs` 8 条（owns/BadSpec/cells/power/write/reset/resync/snapshot）+ `plan.rs` 冻结测试 2 条（F03/F04 各 1）+ `lib.rs` 守卫 2 条（F03/F04 各 1）+ dispatch 家族表测试 | `cargo test -p fceux11-mapper --lib`：基线 340 → F03 后 353 → op27+F04 后 **365** |
| 交付文档 | `docs/plans/agent/P3-2B-D.md` | 本文件 |

---

## 三、锚来源（legacy 捕获，禁止重捕获）

- `tests/fixtures/golden_origF03_fingerprint.txt`（8 board，**189 步**）：只读比对、未重捕获、未改 fixture。
- `tests/fixtures/golden_origF04_fingerprint.txt`（5 board，**105 步**）：只读比对、未重捕获、未改 fixture。
- `mapper_p3d_anchor_test` 实测：`origF03: 189 steps, 0 mismatches`、`origF04: 105 steps, 0 mismatches`（七族全部 0 mismatches；`Passed: 393 / Failed: 0`）。

---

## 四、迁移说明

### Rust 状态机 `src/rust/crates/fceux11-mapper/src/boards/f03.rs`（新，1133 行）

- `F03`：单一族模块，`kind_for(board)` / `owns_board(board)` 只认 617..624；未知 board → `BadSpec`。
- 每板 cells 顺序 / tag / 长度逐字 legacy `StateRegs`（**dead legacy statics 不保存**）：
  - 617 `BREG(1), RREG(1), RMODE(1)`；618 `IRQC(1), IRQA(1), PRG(2), CHR(8), MIRR(1)`；619 `REG(1), CHR(1)`；620 `PREG(4), CREG(4)`（`dip_switch` 仅运行期）；621 `ADRL(2 LE), DATL(1), HWMO(1)`；622/623 `REGS(1), MIRR(1)`；624 `REGS(2)`。
- 逐板 Sync/写/Reset/Resync 与 legacy 逐字一致（详见提交 `c2ba5ca` 与锚 189 步）；`has_reset()` 为真：617/620/621/622/623/624。
- snapshot：16 字节 StrategyA body（`encode_snapshot(mapper_number, mirror, wram_size_hdr, bat_wram_hdr)`）。

### Rust 状态机 `src/rust/crates/fceux11-mapper/src/boards/f04.rs`（新，5 板 625..629）

- `F04`：单一族模块，`kind_for(board)` / `owns_board(board)` 只认 625..629；未知 board → `BadSpec`。
- 每板 cells 顺序 / tag / 长度逐字 legacy `StateRegs`：
  - 625 `PREG(1)`；626 `REGS(4)`；627 `PRG(8), MIRR(1)`；628 `CHR(1)`；629 `BANK(1), BASE(1), LOCK(1), MIRR(1), MODE(1)`。
- 逐板行为（由锚 105 步 + 迁移测试直接 ABI 复证）：
  - **KS7016 (625)**：Power `preg=8` + Sync（`SetPrg8(0x6000,preg)`、`0x8000←0xC`、`0xA000←0xD`、`0xC000←0xE`、`0xE000←0xF`、`SetChr8(0)`，6 ops）+ Read(CartBR 0x6000-0xFFFF) + Write(164 `0x8000-0xFFFF`)；写 `mask=(A&0x30)`、`match A&0xD943`：`0xD943` ∧ mask==0x30 ⇒ `preg=8|3` 否则 `(A>>2)&0xF` + Sync；`0xD903` ∧ mask==0x30 ⇒ `8|((A>>2)&3)` 否则 `8|3` + Sync；其它 case 不 Sync（空 plan）。**无 Reset**，设 StateRestore。
  - **KS7031 (626)**：Power = Sync（regs 初值 0：4×`SetPrg2r(0, 0x6000/0x6800/0x7000/0x7800, reg[i])` + 16×`SetPrg2r(0, 0x8000+0x800*i, 15-i)` + `SetChr8(0)` = 21 ops）+ Read(CartBR 0x6000-0xFFFF) + Write(165 `0x8000-0xFFFF`)；写 `reg[(A>>11)&3]=V` + Sync（无条件）。**无 Reset**，设 StateRestore。
  - **KS7057 (627)**：Power = Sync（8×`SetPrg2r(0, 0x6000..0x9800 ← reg[4,5,6,7,0,1,2,3])`、`SetPrg8(0xA000,0xD)`、`SetPrg16(0xC000,7)`、`SetChr8(0)`、`SetMirror(mirror)` = 12 ops）+ Read(CartBR 0x6000-0xFFFF) + Write(166 `0x8000-0xFFFF`)；写 `match A&0xF003`：`0x8000..0x8003/0x9000..0x9003⇒mirror=V&1`、`0xB000/B001⇒reg[0] lo/hi`、`0xB002/B003⇒reg[1]`、`0xC000..C003⇒reg[2]/reg[3]`、`0xD000..D003⇒reg[4]/reg[5]`、`0xE000..E003⇒reg[6]/reg[7]`（lo=`(r&0xF0)|(V&0x0F)`，hi=`(r&0x0F)|(V<<4)`）+ Sync；其它无 Sync。**有 Reset = Sync（不清 state）**，**不设 GameStateRestore**。
  - **LE05 (628)**：Power = Sync（4×`SetPrg2r(0, 0xE000/0xE800/0xF000/0xF800, 0)` + 4×`SetPrg8r(1, 0x6000/0x8000/0xA000/0xC000, 3/0/1/2)` + `SetChr8(chr&1)` + `SetMirror(MI_V=1)` = 10 ops）+ Read(CartBR 0x6000-0xFFFF) + Write(167 `0x8000-0xFFFF`)；写 `chr=V` + Sync。**无 Reset，不设 GameStateRestore**。
  - **T-262 (629)**：Power `lock=bank=base=mode=0`（**mirr 不清**）+ Sync（`SetChr8(0)`、`SetPrg16(0x8000, base|bank)`、`SetPrg16(0xC000, base|(mode?bank:7))`、`SetMirror(mirr)` = 4 ops）+ Write(168 `0x8000-0xFFFF`) + Read(CartBR 0x8000-0xFFFF)；写：`if lock==0 { base=((A&0x60)>>2)|((A&0x100)>>3); mode=A&0x80; mirr=((A&2)>>1)^1; lock=(A&0x2000)>>13; } bank=V&7; Sync();`（无条件 Sync）。**有 Reset = 清零 lock/bank/base/mode（mirr 不清）+ Sync**，设 StateRestore。
- `has_reset()`：627/629 为真，625/626/628 为假；`has_restore()`：625/626/629 为真，627/628 为假。
- snapshot：16 字节 StrategyA body（同 F03）。

### C++ 桥 `src/mapper_p3d_rust.{h,cpp}`（唯一 C-ABI 调用点；GPL 头 + CRLF）

- 扩展为 F03+F04 共 13 板（617..=629）：`fceu11::P3DRustInit(info, board)` → `release` → `make_spec` → `create_context` → `register_cells`；621 绑定 `ADRL/HWMO` cell 指针；`info->Power=P3DRustPower`；`board_has_reset(board)`（617/620/621/622/623/624/627/629）决定 `info->Reset=P3DRustReset`；`board_has_restore(board)`（除 627/628 外）决定是否安装 `GameStateRestore=P3DRustStateRestore`。
- `kReads`：handler 160 → `P3DRustEh8813aRead`（`latch&0x40` 时 `A=(A&0xFFF0)+hw_mode` 后 `CartBR(A)`）；CartBR 由执行器按 id 0 特判，无需表项。
- `kWrites`：13 条写 thunk（155..168 中去除读 160）→ `forward_write` → `fceux11_mapper_write(g_state.ctx, A, V, 0, &g_plan)` → `apply_plan`。
- 13 个 legacy 文件裁剪为 trampoline（保留 GPL 头/既有注释）：F03 8 个 + F04 `ks7016.cpp / ks7031.cpp / ks7057.cpp / le05.cpp / t-262.cpp`，Init 只调 `fceu11::P3DRustInit(info, 617..629)`；未改 `unif_bmap.h` / 注册状态。

---

## 五、变异体（F03 5/5 + F04 6/6 实跑闭合：注入→红→还原→绿，无残留）

### origF03（Rust 腿基线 `cargo test -p fceux11-mapper --lib` 353/0）

| # | 注入点（`boards/f03.rs`） | 预期红点 | 实跑读数 |
|---|---|---|---|
| M1 | 80013-B 写地址解码 `(addr >> 13) & 3` → `>> 12` | 写分支 | 红 352/1，exit 101 → 还原 353/0 |
| M2 | BS-5 cell tag `CREG` → `CRGE` | cells 顺序/tag | 红 352/1 → 还原 353/0 |
| M3 | snapshot `mapper_number` → `.wrapping_add(1)` | snapshot | 红 352/1 → 还原 353/0 |
| M4 | HP898F 写门控 `(addr & 0x6000) == 0x6000` → `== 0` | 写/映射分支 | 红 352/1 → 还原 353/0 |
| M5 | `BOARD_GS2004 => Kind::Gs2004` → `Kind::Gs2013` | 板码/映射分支 | 红 352/1 → 还原 353/0 |

### origF04（6 条，覆盖写/映射分支、cells、snapshot、桥/handler、UNIF 板码）

| # | 注入点 | 门禁 | 实跑读数 |
|---|---|---|---|
| M1 | `boards/f04.rs`：KS7016 `0xD943` 臂 `mask == 0x30` → `mask == 0x00` | 写分支 | `mapper_p3d_migration_test` 红 **499/4**（`$D973 setprg8(0x6000,0x0B)` 等），exit 8 → 还原 **503/0** |
| M2 | `boards/f04.rs`：KS7031 Sync 低区步长 `<< 11` → `<< 10` | 映射/Sync | 红 **501/2**（`power setprg2r(0x7800,0)`、`$F800 setprg2r(0x7800,0x0B)`）→ 还原 **503/0** |
| M3 | `boards/f04.rs`：KS7031 cell `REGS(4)` → `REGS(3)` | cells | 红 **501/2**（`cell len REGS`、`REGS[3]=0x0B`）→ 还原 **503/0** |
| M4 | `boards/f04.rs`：snapshot `mapper_number` → `mapper_number + 1` | snapshot | `cargo test ... f04::tests::snapshot` 红 0/1（625→626，字节 `[114,2,0,0] != [113,2,0,0]`），exit 101 → 还原 **1/0** |
| M5 | `src/mapper_p3d_rust.cpp`：`board_has_reset` 删去 `case 627u` | 桥/handler | `mapper_p3d_anchor_test` 红 **392/1**（`origF04: 105 steps, 1 mismatches`，`FAIL: origF04/ks7057_hooks_init`），exit 8 → 还原 **393/0** |
| M6 | `unif.rs`：T-262 `board_code 629` → `630` | UNIF 板码 | `cargo test -p fceux11-formats` 红 0/1（`T-262 carries an implausible board code 630`）+ `gen_unif_board_codes.py --check` 红（`mismatches 1`，exit 1）→ 还原 **1/0 / mismatches 0** |

**等价变异体观察**：C++ 桥 `kWrites` thunk 互换是等价变异体（所有 thunk 转同一 `g_state.ctx`，handler id 只进日志），不计入。

---

## 六、门禁读数（F03+F04 最终态）

| 门禁 | 读数 |
|---|---|
| 全量构建（`cmake --build build/wt-p3d-build --parallel 6`，VS 18 + Ninja，Release） | **EXIT=0**（分多次续跑后完成） |
| `ctest -LE perf` | **94/94 passed，0 failed**，132.77s，CTEST_EXIT=0（含 `mapper_p3d_anchor_test`、`mapper_p3d_migration_test`、`mapper_unif_table_test`、`mapper_op_prg2r_test`、`mapper_load_test` 等） |
| `mapper_p3d_anchor_test` | **Passed 393 / Failed 0 / RESULT: PASSED**；`origF03: 189 steps, 0 mismatches`、`origF04: 105 steps, 0 mismatches`（golden 未重捕获） |
| `mapper_p3d_migration_test` | **Passed 503 / Failed 0 / RESULT: PASSED**（F03 293 + F04 210 断言） |
| `cargo test -p fceux11-mapper --lib` | **365 passed / 0 failed** |
| `cargo test -p fceux11-formats --lib` | **171 passed / 0 failed** |
| `cargo test -p f11qa --lib` | **185 passed / 0 failed** |
| `scripts/license_headers/check.py` | scanned **700** / allowed **58** / OK，**EXIT=0** |
| `gen_unif_board_codes.py --check` | `checked 158 names, rust-covered 80, mismatches 0`，**EXIT=0** |
| `mapper_legacy_audit.py --self-test` | **5/6**（仅 M6 对 PLAN_BASELINE 偏差；按要求**未 rebase PLAN_BASELINE**） |
| 变异体 | **F03 5/5 + F04 6/6** 闭合 |

**`mapper_legacy_audit.py --self-test` M6 偏差（PLAN_BASELINE 未改，供集成者统一 rebase）**：`unif_rust` 计划 67 / 实测 **80**；`unif_legacy` 91 / **78**；`init_rust` 155 / **168**；`init_legacy` 186 / **173**；`registered_legacy_init` 173 / **160**；`legacy_files_registered` 118 / **105**；`legacy_lines_registered` 20318 / **19333**；`init_total` 341=341、`unregistered_legacy_init` 13=13。

---

## 七、UNIF 落表（本组 13 板，已随本提交提交）

`src/rust/crates/fceux11-formats/src/unif.rs`：
- `UNIF_RUST_BOARD_COUNT`：`67` → **`80`**（注释 80 Rust + 78 legacy）。
- 13 行 `board_code`（行号为当前文件）：
  - F03：`AX5705`(L181)=618、`BB`(L186)=619、`BS-5`(L191)=620、`GS-2004`(L291)=622、`GS-2013`(L296)=623、`EH8813A`(L796)=621、`HP898F`(L801)=624、`80013-B`(L826)=617
  - F04：`KS7016`(L341)=625、`KS7031`(L356)=626、`KS7057`(L371)=627、`LE05`(L376)=628、`T-262`(L656)=629
- 冻结测试 `test_board_table_counts_and_coverage_are_frozen`：上界 `board_code <= 335` → `<= 629`；`covered == 80`、`UNIF_BOARDS.len() - covered == 78`。

`tests/f11qa/boards/mapper_unif_table_test.cpp`：
- `matched == 45 && unregistered_covered == 35`（30→35，`matched` 45 不变）；`covered == 80`；`legacy == 78`；注释/文案 75/83→80/78、30/75→35/80。

---

## 八、共享文件改动逐项 + 合并注意

| 文件 | 最小改动 | 合并注意 |
|---|---|---|
| `src/rust/crates/fceux11-mapper/src/boards/mod.rs` | `pub mod f03;` + `pub mod f04;` | 追加 |
| `src/rust/crates/fceux11-mapper/src/dispatch.rs` | import F03/F04、`impl MapperBoard for F03/F04`、`create_f03/create_f04`、`FAMILIES` 末尾 `f03`/`f04` 行、测试名单与 owns/create 断言 | FAMILIES 顺序表末尾追加 |
| `src/rust/crates/fceux11-mapper/src/plan.rs` | +14 常量（`HANDLER_P3_F03_*=155..163`、`HANDLER_P3_F04_*=164..168`）；header-sync 列表 +14；冻结测试 2 条 | id 区间独占 155..168 |
| `src/rust/build.rs` | +14 行 `#define FCEUX11_MAPPER_HANDLER_P3_F03_F04_* 155..168` | 与 plan.rs 常量锁绑定 |
| `src/mapper_rust_exec.cpp` | +14 条 `static_assert`（155..168） | op 27 分支已由 cherry-pick `4994564` 带入 |
| `src/rust/crates/fceux11-mapper/src/lib.rs` | 守卫测试 `orig_f03_boards_are_rust_backed`（8 Init）+ `orig_f04_boards_are_rust_backed`（5 Init + 桥 needle `board_has_restore`） | 名单已含 `mapper_p3d_rust.cpp` |
| `src/mapper_p3d_rust.{h,cpp}` | 扩展 13 板：`board_has_reset` +627/629、`board_has_restore`（627/628 false）、5 个写 thunk 164..168、`kWrites` +5 | 仍为唯一 C-ABI 调用点 |
| `src/boards/{ks7016,ks7031,ks7057,le05,t-262}.cpp`（F04）与 F03 8 文件 | 裁剪为 `fceu11::P3DRustInit(info, 617..629)` trampoline | 族内独占；注册状态不变 |
| `src/rust/crates/fceux11-mapper/src/boards/f04.rs` | 新族模块（5 板 + 8 单测） | 新增文件 |
| `src/rust/crates/fceux11-formats/src/unif.rs`、`tests/f11qa/boards/mapper_unif_table_test.cpp` | 13 行板码 + 80/78 计数（本提交） | 见 §七 |
| `tests/f11qa/boards/mapper_p3d_migration_test.cpp` | F03 8 函数 + F04 5 函数（`test_ks7016/ks7031/ks7057/le05/t262`），503 断言 | 同文件扩展，不新增 ctest 项 |
| 其余既有测试/金标、`tests/fixtures/golden_origF*`、`ffi.rs`、`state_cells.rs`、`events.rs`、`mapper_rust_bridge.*`、`maps_cases/`、`tests.json`、A1 名单、`ines_bmap.h`、`unif_bmap.h`、版本号 / CHANGELOG / AGENTS / 计划文档 | **未改** | — |

---

## 九、Caveat / 未验证项

1. **PLAN_BASELINE 未 rebase**（按要求）：`mapper_legacy_audit.py --self-test` 5/6，仅 M6 偏差（§六 列表）；集成者合并后统一处理。
2. **全量重编成本**：改 `src/rust/build.rs` / `src/CMakeLists.txt` 触发生成头重写与 C++ 全量重编；并行构建时链接耗时长（多次续跑后 BUILD_EXIT=0）。
3. **未验证项**：未跑 `-L perf` 性能测试、未跑 CI、未跑真实 GUI；未改版本号 / CHANGELOG / AGENTS / 主计划 / 协议 / 基线文档；未 push、未建分支、未触碰主树。
4. **保留的独立提交**：`c2ba5ca`（origF03）、`4994564`（op 27 cherry-pick，原 `fa6e37d`）、本提交（origF04 + UNIF 落表 + 文档）。
