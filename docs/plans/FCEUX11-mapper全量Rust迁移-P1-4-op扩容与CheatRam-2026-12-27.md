# FCEUX11 — mapper 全量 Rust 迁移 · P1-4 · op 9/10 实装 + op 22/23 新增 + CheatRam 扩 cell

> **状态：P1-4 完成（r1）· 计划语言补齐到 op 1..=23 · 未迁任何板 · 未改 ABI 签名 / 布局**
> 计划主线：`docs/plans/FCEUX11-mapper全量Rust迁移-构建计划-2026-12-26.md`（r11）
> 前序：P1-0（rev 6 定档）· P1-1（tick）· P1-2（音频 6 入口）· P1-3（全地址 PPU 事件 + hook2）· 基线 `main` @ `8de509e`
> 记录日期：2026-12-27

---

## 〇、结论

1. **显式推翻 op 9 / op 10 的历史「保持拒绝」裁决（主计划 §八.4 要求的单独评审记录）**：业主对 P1 的「一次性做完 P1」授权覆盖该裁决 ⇒ 本轮实装 `SetMirrorW`（9）与 `SetNtaMem`（10）。执行器不再把这两个 kind 报成 not implemented。
2. **计划语言补齐到 1..=23**：新增 op 22 `SetupPrgMapping` / op 23 `SetupChrMapping`（G7：运行期 chip 缓冲 = WRAM 或 state cell）；`CheatRam`（13）扩到任意 cell + 字节偏移（G8）。`PlanOp` / `MapperSpec` / `MapperInit` / `MapperCell` **布局全部不变**，ABI **仍是 rev 6**。
3. **统一的内存源编码（一次定死，四个 op 共用）**：`aux`（op 22/23 在 `a`）一个字节：`0` = 上下文 WRAM；`1..=24` = cell `id-1`；`254` = CHR chip 0 当前缓冲；`255` = `NTARAM`（仅 op 10 允许）。未知 / 越界 / 该 op 不允许的源一律 **硬错**（不夹取、不静默跳过）。
4. **既有族零回归**：四族（nrom / latch / addrlatch / mmc3）发出的 op 编码逐字节未变（`aux=0, offset=0` 即旧编码），冻结指纹与 byte-diff 176 案全绿。
5. **新门禁** `mapper_op_p1_4_test`（ctest **75 → 76**，37 条断言）；**变异体 9/9 闭合**（Rust 2 条 + C++ 7 条）。

---

## 一、op 编码（被评审的契约）

| kind | 语义 | 字段编码 | Rust 构造器 |
|---|---|---|---|
| 9 `SetMirrorW` | `setmirrorw(v0,v1,v2,v3)` | `a = v0 \| v1<<8 \| v2<<16 \| v3<<24`（四页号一字节一个，按参数序） | `PlanOp::set_mirror_w` |
| 10 `SetNtaMem` | `setntamem(src+off, ram, page)` | `aux = 内存源`，`a = offset`，`b = page \| ram<<8`（page 0..=3，ram 0/1，高位必须 0） | `PlanOp::set_nta_mem` |
| 13 `CheatRam` | `FCEU_CheatAddRAM(pages, addr, src+off)` | `aux = 内存源`（0=WRAM / 1+k=cell k），`a = pages \| off<<8`，`b = addr` | `PlanOp::cheat_ram` |
| 22 `SetupPrgMapping` | `SetupCartPRGMapping(chip, p, size, ram)` | `aux = chip`，`a = 内存源`（WRAM 或 cell，**不接受** 254/255），`b = size \| ram<<31` | `PlanOp::setup_prg_mapping` |
| 23 `SetupChrMapping` | `SetupCartCHRMapping(chip, p, size, ram)` | 同 22 | `PlanOp::setup_chr_mapping` |

**兼容性**：P1-4 之前 `CheatRam` 的推送形态是 `aux=0, a=pages, b=addr`，即新编码的 `offset=0` 特例 ⇒ 既有板（nrom / latch / addrlatch / mmc3 全部 `CheatRam` 推送点）产出的字节**逐字相同**。

**为什么既有裁决被推翻且现在可表达**：旧注释写「c/d 或内存指针无法在一个 op 里表达」；P1-4 把 c/d 打包进 `a`、把指针改为「源 + 偏移」的索引（不跨 ABI 传裸指针；cell / WRAM 的地址由 C++ 执行器用 `Env` 自己解析）。

**内存源 id**（`plan.rs` 常量，生成头同名 `#define` 锁定）：`MEM_WRAM=0` · `MEM_CELL_BASE=1`（`mem_cell(i)=1+i`，const 断言 `i < MAX_CELLS`）· `MEM_CHR0=254` · `MEM_NTARAM=255`。`254/255` 是引擎缓冲，只允许 op 10 使用（把 PRG/CHR chip 指向引擎自己的 NT 缓冲不是一块板能表达的意思 ⇒ 硬错）。

---

## 二、改动清单

| 文件 | 改动 |
|---|---|
| `src/rust/crates/fceux11-mapper/src/plan.rs` | 新增 `OpKind::SetupPrgMapping=22` / `SetupChrMapping=23`；新增内存源常量 + 5 个 `PlanOp` 构造器；枚举文档写明 9/10/13 的新编码；测试补 22/23 编号锁 + 新测 `p1_4_op_encodings_are_frozen`（打包位 / 源 id 全锁）+ 常量-生成头清单补 6 条 |
| `src/rust/build.rs` | 手写 `#define` 清单补：`FCEUX11_MAPPER_OP_SETUP_PRG_MAPPING 22` / `_SETUP_CHR_MAPPING 23` / `MEM_WRAM 0` / `MEM_CELL_BASE 1` / `MEM_CHR0 254` / `MEM_NTARAM 255` |
| `src/mapper_rust_exec.h` | `Env` 新增 `const MapperCell* cells; uint32_t cell_count;`（P1-4 注释） |
| `src/mapper_rust_exec.cpp` | 新版注释（1..=23）；6 条 `static_assert`（op 22/23 + 4 个源常量）；匿名命名空间新增 `resolve_mem(env, source, allow_engine)`；op 9/10/13 改为真实现；新增 op 22/23 两个 case（源宽 > 255 硬错）；`#include "ppu_class.h"`（`NTARAM`） |
| `src/mapper_rust_bridge.h` / `.cpp` | `BridgeState` 新增 `cells` / `cell_count`；`create_context` 从 `MapperInit` 借入（cell 表活在上下文里）；`release` 清空；`make_env` 前递给执行器 |
| `tests/f11qa/boards/mapper_op_p1_4_test.cpp` | **新门禁**（37 条断言；ctest **75 → 76**） |
| `tests/CMakeLists.txt` | 注册新测试 |

---

## 三、新门禁 `mapper_op_p1_4_test`（37 条）

| 覆盖面 | 断言 |
|---|---|
| op 9 | 接受（不再拒绝）；四页字节按参数序落到 `vnapage[0..3]`；换一组参数仍按各自位置生效（杀字节交换） |
| op 10 | NTARAM / CHR chip 0 / WRAM / cell 四种源 + offset 落到 `vnapage[page]`；`ram=1` 置位、`ram=0` 清零对应 `PPUNTARAM` 位；拒绝不存在的 cell id / 未知源 / page>3 / ram>1 / `b` 高位非零（5 条硬错腿） |
| op 13 | 旧编码（aux=0, offset=0）仍指向上下文 WRAM（用 `FCEU_CheatSetByte` 写字验证）；cell 源 + offset 经 `CheatRPtrs` 落到 `cell[offset + (A-A0)]` 且 WRAM 不受影响；拒绝越界 cell 与引擎专有源 |
| op 22 / 23 | 指向 cell / WRAM 后 `prg_ptr/prg_size/prg_ram` 或 `chr_ptr/chr_size/chr_ram` 逐项正确（size 与 ram 位解码分别验）；拒绝越界 cell / 引擎专有源 / 源值大于一字节 |
| 桥接线 | 活 MMC3 上下文 `init.cell_count > 0`；`create_context` 把 cell 表复制进 `BridgeState`；`make_env` 前递 `cells` / `cell_count` / `wram`；在该 Env 上跑一条 op 22（源=cell 0）得到 `g_bus.prg_ptr()[0x10] == init.cells[0].ptr`；`release` 清空 |

---

## 四、变异体（9/9 实跑闭合）

> 脚本 `build/mapper_audit/_mut_p1_4.py`（一次性产物，不入库）；每条注入 → 红（命中预期断言）→ 还原 → 绿。

| # | 注入点 | 预期红点 | 实跑 |
|---|---|---|---|
| **M-F1** | `plan.rs`: `SetupChrMapping = 23` → `24` | Rust `op_kinds_are_stable_numbers` | RED-OK → GREEN-OK |
| **M-F2** | `plan.rs`: `set_nta_mem` 的 `ram << 8` → `<< 9` | Rust `p1_4_op_encodings_are_frozen` | RED-OK → GREEN-OK |
| **M-F3** | `exec.cpp`: op 9 解包把 v1/v2 字节交换 | C++「unpacks the four page bytes in argument order」 | RED-OK → GREEN-OK |
| **M-F4** | `exec.cpp`: op 10 把 `ram` 硬编码成 0 | C++「ram=1 sets the page's PPUNTARAM bit」 | RED-OK → GREEN-OK |
| **M-F5** | `exec.cpp`: cell 解析 `source - MEM_CELL_BASE` → `source`（错一格） | C++「kind 10 maps a state cell」 | RED-OK → GREEN-OK |
| **M-F6** | `exec.cpp`: CheatRam 丢掉偏移（`base + offset` → `base`） | C++「kind 13 maps cheat address A to cell + offset」 | RED-OK → GREEN-OK |
| **M-F7** | `exec.cpp`: op 22 的 `ram` 位解码改为恒 0 | C++「kind 22 points the chip at the cell with size and ram=1」 | RED-OK → GREEN-OK |
| **M-F8** | `bridge.cpp`: `make_env` 不再前递 `cells` / `cell_count` | C++「make_env forwards the cell table to the executor」 | RED-OK → GREEN-OK |
| **M-F9** | `exec.cpp`: op 10 去掉 `page > 3` 校验 | C++「kind 10 refuses a page outside 0..=3」 | RED-OK → GREEN-OK |

---

## 五、验证读数（实测）

| 门禁 | 读数 |
|---|---|
| Release 全量构建 | **EXIT=0** |
| `ctest -LE perf` | **76 / 76**（P1-3 的 75 + `mapper_op_p1_4_test`） |
| `cargo test -p fceux11-mapper --lib` | **208 / 0**（207 + `p1_4_op_encodings_are_frozen`） |
| `cargo test -p f11qa` | **185 / 0**（lib）+ **15 / 0**（集成 5+6+4） |
| 四族冻结指纹 / byte-diff 176 案 | 逐字不变（ctest 全绿） |
| 许可证头 | 680 / 58 EXIT=0 |
| 变异体 | **9 / 9** 闭合 |

---

## 六、CI #249 暴露的连带旧断言（r2）

| 项 | 内容 |
|---|---|
| 现象 | **F11QA #249 唯一红项** `mapper_p1_framework_test`：P1-a 段旧断言「kind 9/10 仍被拒绝（D2）」在 P1-4 推翻该裁决后失效（`FAIL: kind 9 (SetMirrorW) is still refused (D2)`） |
| 修复 | 删除这两条旧拒绝腿（注释标明「已由 P1-4 接线，正向覆盖在 `mapper_op_p1_4_test`」），保留 unknown-kind 硬错腿（`99` 仍必须拒绝）。与 P1-0 中「两处旧版号断言随 rev 6 同步」同性质的连带更新 |
| 本机漏检根因 | 本地 `build/` 的 ninja 记录 `#deps 0`（头文件依赖未入库）⇒ 目标级构建不会重编其他测试 `.obj`：① `mapper_p1_framework_test` 跑的是旧可执行文件（旧断言反而「通过」）；② `mapper_handler_table_test` / `mapper_op_setchr8r_test` / `mapper_op_setchrmapping_test` 的 `12-23` 旧 `Env` 布局 obj 重链后直接段错误（`Env::last_plan_len` 偏移 0x30→0x40）。处置：刷新全部源文件 mtime 触发等价的干净重编后 `ctest` **77/77**（77 个测试可执行文件均为本源编译）。**CI 是干净构建，不受此坑影响** |
| 教训 | 改共享头（`mapper_rust_exec.h` / `mapper_rust_bridge.h` / 生成头）后，本机必须做**全源重编**再跑 ctest；目标级构建只能用于单个测试编译错误的快速迭代 |

---

## 七、未做 / 后续

| 项 | 留给谁 | 备注 |
|---|---|---|
| 真正的板级 `setmirrorw` / `setntamem` 推送点（`ks7037` / `sachen` / `90` / `n106` / `cheapocabra`） | **P3** | P1-4 只让 op 可表达；migration 时按板各自推 op 并用构造器 |
| `bandai` EEPROM / Flash 状态机、条码薄壳 | **P3 / 专项** | 不在 P1-4 |
| UNIF 板名表与 profile（P1-5b） | **P1-5** | 下一步 |

---

## 七、变更记录

| 轮次 | 日期 | 内容 |
|---|---|---|
| **r1** | **2026-12-27** | **P1-4 完成：op 9/10 实装 + op 22/23 新增 + CheatRam 扩 cell。**
| **r2** | **2026-12-27** | **CI #249 红 → 修 `mapper_p1_framework_test` 旧断言（D2 已推翻）。** 删去「kind 9/10 仍被拒绝」两条旧腿（正向覆盖在 `mapper_op_p1_4_test`），保留 unknown-kind 硬错腿；本机漏检根因 = 本地 ninja `#deps 0` 未跟踪头依赖（目标级构建留下 3 个旧 `Env` 布局测试 obj 崩溃 + 1 个旧断言二进制假绿）；全源重编后 `ctest` **77/77** 全绿。 | ① Rust：`OpKind::SetupPrgMapping=22` / `SetupChrMapping=23`；内存源常量 + 5 个带位域断言的 `PlanOp` 构造器；`p1_4_op_encodings_are_frozen` 锁打包；编号/连续性测试扩到 1..=23；build.rs 手写清单 +6 条 ⇒ mapper crate **207 → 208**；② C++：`Env`/`BridgeState` 加 `cells`/`cell_count` 并在 `create_context`/`make_env`/`release` 三处接线；`resolve_mem` 统一解析内存源；op 9/10 真实现（含 page/ram/源校验硬错）；op 13 扩到 cell + 偏移；op 22/23 新 case；6 条 `static_assert`；③ 新门禁 `mapper_op_p1_4_test`（37 断言）⇒ ctest **75 → 76**；④ 变异体 **9/9** 闭合；⑤ 验证：构建 EXIT=0 · ctest **76/76** · mapper crate **208/0** · f11qa **185+15 / 0** · license **680/58** · 四族指纹零漂移。**未迁板、未改 ABI 签名与布局、未改版本号。** |
