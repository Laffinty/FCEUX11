# FCEUX11 — mapper 全量 Rust 迁移 · P3-3B 迁移派活基线

> **状态：r2 · 2027-01-01 · 集成者派活（4 个 detached worker，迁移 12 个中风险族）**
> 主线：`docs/plans/FCEUX11-mapper全量Rust迁移-构建计划-2026-12-26.md`（r23）
> 协议：`docs/plans/FCEUX11-mapper全量Rust迁移-P3-族划分与并行执行协议-2026-12-27.md`（r10）
> 上一步：`docs/plans/FCEUX11-mapper全量Rust迁移-P3-第3批锚先行收口-2026-12-30.md`（P3-3A 已收口）
> 基线：`main` @ `2e24cb1`（工作区干净 · 主树 `build/` 已统一为 Release）
> r2 变更：按只读取证补齐 **lib.rs 三处名单 + 每族守卫测试**、**unif.rs 冻结计数**、**守卫只扫 `kReads[]`/`kWrites[]`**、**dispatch `spec(99)` 冲突归属**、**gen 脚本对 trampoline 形态的要求**。

---

## 〇、范围

把 P3-3A 已补齐族级冻结锚的 **12 个中风险族（稳定键 `origH01`..`origH12`）/ 21 个 legacy 板文件**迁到 Rust 后端。
**只迁这 12 族**；不改其它族、不动框架冻结面、不新增 op。

## 一、分组（沿用 P3-3A 分组，锚交付文档一一对应）

| Worker | worktree | 稳定键 | legacy 板文件 | 锚交付文档（必读） |
|---|---|---|---|---|
| **A** | `build/wt-3b-a` | `origH01` | 34.cpp, 82.cpp, 99.cpp, lh32.cpp, 156.cpp, 177.cpp, 246.cpp, ks7012.cpp | `docs/plans/agent/P3-3A-A.md` |
| **B** | `build/wt-3b-b` | `origH02`/`H03`/`H04`/`H05` | sc-127.cpp, famicombox.cpp, 15.cpp, edu2000.cpp, 164.cpp, 112.cpp | `docs/plans/agent/P3-3A-B.md` |
| **C** | `build/wt-3b-c` | `origH06`..`origH10` | ks7037.cpp, pec-586.cpp, 190.cpp, 32.cpp, 186.cpp | `docs/plans/agent/P3-3A-C.md` |
| **D** | `build/wt-3b-d` | `origH11`/`H12` | 68.cpp, sachen.cpp | `docs/plans/agent/P3-3A-D.md` |

**必读范式（第 2 批已迁族的真实样板）**：
- Rust 族模块：`boards/f03.rs`（UNIF-only 多板）、`boards/f11.rs`、`boards/f19.rs`；trait 适配器在 `dispatch.rs`（`impl MapperBoard for F03` ≈ `dispatch.rs:1195-1244`）
- C++ 桥：`src/mapper_p3d_rust.{h,cpp}`、`src/mapper_p3b_rust.{h,cpp}`
- 迁移提交全貌（文件足迹）：`git show --stat c2ba5ca`（origF03）、`git show --stat 221c6b9`（origF02）、`git show --stat b9bf082`（origF19）
- 共享文件改动形态：`git show 221c6b9 -- src/rust/crates/fceux11-mapper/src/dispatch.rs src/CMakeLists.txt scripts/mapper_audit/mapper_legacy_audit.py`
- 每族守卫测试样板：`src/rust/crates/fceux11-mapper/src/lib.rs:1715`（`orig_f03_boards_are_rust_backed`）
- 族级锚探针/测试：`tests/f11qa/boards/mapper_b3<a|b|c|d>_anchor_probe.h` / `_anchor_test.cpp`

## 二、命名与结构约定（本批统一）

- Rust 族模块：`src/rust/crates/fceux11-mapper/src/boards/h01.rs` … `h12.rs`；族名（`FAMILIES.name` 与 dispatch 锁里的字符串）用 `h01`..`h12`。
- **每个 worker 一座桥**（沿用第 2 批）：A=`src/mapper_p3e_rust.{h,cpp}`、B=`p3f`、C=`p3g`、D=`p3h`。桥内可承载本组多个族。
- ⚠️ **桥的 handler 表必须恰好命名为 `kReads[]` / `kWrites[]`（每桥一张读表 + 一张写表，桥内多族共用同一对表）**。守卫 `every_bridge_handler_table_has_unique_non_reserved_ids` 只扫描这两个固定名字（`lib.rs` 里的扫描标记是 `"ReadHandlerEntry kReads[]"` / `"WriteHandlerEntry kWrites[]"`）——用 `kF11Reads[]` 这类名字会**逃过守卫**（第 2 批 p3b 就是守卫盲区）。**本批必须进守卫。**
- **桥入口名必须以 `RustInit` 结尾**（如 `P3ERustInit`），trampoline 形态必须是
  `void UNLKS7012_Init(CartInfo* info) { fceu11::P3ERustInit(info, 630); }`
  ——`gen_unif_board_codes.py` 用正则 `\w*RustInit\s*\(\s*[^,]+,\s*([^)]+)\)` 从 Init 体里取板码；板码写**字面量**或**全仓唯一可解析的 `constexpr uint32_t`**（否则脚本 `SystemExit`）。
- legacy 板文件**就地裁剪为 trampoline**：保留 GPL 头 / 既有 include / 既有 `MapperEntryRegister` 块，函数体只留桥调用。**不得删除公共 Init 符号、不得删文件、不得改 Init 名**（族级锚探针与 `lib.rs` 守卫都靠它）。裁剪后文件内**不得**再出现 `Sync` / `AddExState` / `StateRegs` / `info->Power` / `info->Reset` / `GameStateRestore` / `SetReadHandler` / `SetWriteHandler`（`lib.rs` 守卫会扫描）。
- **不要自行新增 `MapperEntryRegister` 块**（含 `246.cpp` / `pec-586.cpp` / 各 UNIF-only 文件）。若门禁要求注册状态变化 ⇒ **报告集成者**（A1 名单由集成者统一处理）。

## 三、资源分配（集成者已裁决，worker 不得自行改号）

### 3.1 handler id（按第 3 批裁决 D1：唯一性范围 = 每桥表 × 方向）

- **定义位置**：C++ 常量写在**你自己的桥文件里**（`constexpr` / `const`，D1 守卫会解析桥内别名，含 `static_cast<...>()` 包装与链式别名；latch 桥的 `kLatchWriteHandlerId` 就是这种先例）；Rust 侧**同名同值**常量写在**你的族模块**（`boards/hNN.rs`）里。
- **本批不使用**第 2 批那套「`plan.rs` 常量 + `src/rust/build.rs` 手写 `#define` + `src/mapper_rust_exec.cpp` `static_assert`」三处联动——**禁止改这三个文件**（4 个 worker 会撞同一批共享文件）。D1 守卫同时支持生成头宏与桥内别名，桥内别名是既有合法形态。
- **规则**：同一张 `kReads` 表内唯一、同一张 `kWrites` 表内唯一（桥内多族共用表 ⇒ **跨族也要唯一**）；**禁用 0**（引擎 CartBR/CartBW）；**读表禁用 22**（ANull）；`≤ 255`。优先取 **232..255**（全局未用段，24 个/表），不够时取**本表未用**的 1..231（D1 允许跨桥复用同一数字）。
- **必须加跨语言锁**：一条 Rust 锁测试解析你的桥 `.cpp` 文本，核对每个常量的名字与值和 Rust 侧一致。
- 守卫 `every_bridge_handler_table_has_unique_non_reserved_ids` 必须绿（且你的桥必须被它扫到，见 §二）。
- ⚠️ 若实测发现执行器 / 守卫**必须**把 id 写进生成头 `#define` 才能工作 ⇒ **停下**报告集成者，不得自行改 `plan.rs` / `build.rs` / `mapper_rust_exec.cpp`。

### 3.2 op kind

- 本批**无新 op 需求**：`246` 用既有 op 27 `SetPrg2r`；`origH06`/`origH12` 用既有 op 9 `SetMirrorW`。
- 若实测发现必须新增 op：**停下**，写进交付文档由集成者发放（下一号 **28**）。**不得自行编号、不得改 `plan.rs`。**

### 3.3 cells / plan

- `origH12`（sachen）cells 需求 **23 / 框架上限 24** ⇒ **禁止为该族新增 cell**；其余各族 3–5。cell tag 必须是 **NUL 结尾**字节串（如 `b"ADRL\0"`），顺序即 savestate chunk 顺序，必须与 legacy `SFORMAT` 逐字一致。
- plan 估算上限 4 / 框架上限 32，充裕。

### 3.4 UNIF 板码（新 sentinel 区间 **630..659**，本批只用 630..634）

| 板码 | UNIF 名 | 族 |
|---:|---|---|
| **630** | `KS7012` | origH01 |
| **631** | `SSS-NROM-256` | origH02 |
| **632** | `EDU2000` | origH03 |
| **633** | `KS7037` | origH06 |
| **634** | `LH10` | origH06 |
| 635..659 | **预留给后续批次，禁止占用** | — |

**复用 iNES 号（不申请 sentinel）**：`LH32`→125、`SC-127`→35、`FS304`→164、`NTBROM`→68、`PEC-586`→257、sachen 的 15 个 UNIF 名（`SA-002`/`SA-0036`/`SA-0037`/`SA-009`/`SA-016-1M`/`SA-72007`/`SA-72008`/`SA-9602B`/`SA-NROM`/`Sachen-74LS374N`/`-74LS374NA`/`-8259A`/`-8259B`/`-8259C`/`-8259D`）→ 各自 legacy Init 实际注册的 iNES 号。

**已核实**：iNES 最大板号 **547**（无 ≥600 的 iNES 号）；sentinel `300..335` 与 `600..629` 均已用满；Rust crate 内**无任何 ≥630 的板码**。

## 四、共享文件纪律（**只追加 / 只改自己那几行**，交付文档必须写明精确增量）

| 文件 | 你要做的改动 |
|---|---|
| `src/rust/crates/fceux11-mapper/src/boards/mod.rs` | `+ pub mod h<NN>;` |
| `src/rust/crates/fceux11-mapper/src/dispatch.rs` | `use` + `impl MapperBoard for H<NN>`（薄适配器，委派 `power_into`/`write_into`/`reset_into`/`resync_into`/`state_len`/`snapshot_into`/`meta`/`cells_mut`）+ `h<NN>_owns` / `create_h<NN>` + `FAMILIES` **表尾追加**族行 + 锁测试 `the_table_registers_the_families_in_order` 的 names vec **表尾追加**。⚠️ **不要写死 `FAMILIES[i]` 索引**，改成按 `name` 查找该行再断言 `owns`（4 worker 并行会撞索引）。 |
| 同上 · **`an_unclaimed_board_is_a_bad_spec`** | ⚠️ 该锁当前用 `spec(99)` 当「未认领板」，而 **99 属 origH01** ⇒ **由 worker A 负责**换成另一个确实无族认领的板号（自行核实）。**B/C/D 不要动它**；若你们撞到同类冲突，报告集成者。 |
| `src/rust/crates/fceux11-mapper/src/lib.rs` | ① `only_the_bridge_files_call_the_mapper_c_abi`（≈`:196`）名单 + 你的桥文件；② `the_family_bridges_use_the_shared_template`（≈`:705`）名单 + 你的桥文件；③ **每族新增一条 `orig_h<NN>_boards_are_rust_backed` 守卫测试**（样板 `:1715`）：逐板断言「公共 Init 签名仍在 + 调到 `<桥>RustInit(info, <board>)` + 文件内旧符号清零」+ 桥文件含必要 needle。 |
| `src/CMakeLists.txt` | `+1` 行桥源文件（`SRC_CORE` 段尾） |
| `scripts/mapper_audit/mapper_legacy_audit.py` | `RUST_IMPL_FILES` `+1` 行你的桥文件路径（**不要**改 `PLAN_BASELINE`，由集成者 rebase） |
| `src/rust/crates/fceux11-formats/src/unif.rs` | 该 UNIF 名的 `board_code` 从 `-1` 改成实际码；**同步** `UNIF_RUST_BOARD_COUNT`（现 **100**）与文件内冻结断言（≈`:1359-1377`，`covered == 100` / `158`） |
| `tests/f11qa/boards/mapper_unif_table_test.cpp` | 按实际增量更新四个冻结数：`covered`（现 **100**）、`legacy`（现 **58**）、`matched`（现 **46**）、`unregistered_covered`（现 **54**）。**只增不减**；交付文档写明每个数的新值与增量。（文件头注释里的「frozen at 66」是过期注释，以代码为准。） |
| `tests/CMakeLists.txt` | **文件末尾追加**本组迁移门禁的可执行 + `add_test(... WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})`（⚠️ 3A 踩过 union 合并吞掉 `add_test` 收尾行的坑） |
| `tests/f11qa/boards/mapper_p3<e|f|g|h>_migration_test.cpp` | 本组迁移门禁（**新文件**，只属于你） |
| 本组 legacy 板文件 | 就地裁剪为 trampoline（见 §二） |

**禁止触碰（集成者独占）**：`tests/f11qa/boards/mapper_load_test.cpp`（A1 名单，集成者统一处理 **243 / 246 / 257**）、`tests/tests.json`、`src/rust/crates/f11qa/src/runner/mapper_cases/`（**本批不新增 byte-diff case**，沿用第 2 批口径，避免动 `len == 176` 冻结锁）、`plan.rs`、`src/rust/build.rs`、`src/mapper_rust_exec.cpp`、`ffi.rs`、`mapper_rust_bridge.*`、版本号 / `CHANGELOG.md` / `AGENTS.md` / 主计划 / 协议 / 本文件、**其它 worker 的文件**。

**只报告、不改**：`tests/f11qa/boards/unif_load_test.cpp`（是否需要随迁改计数未证实；若门禁红且指向它 ⇒ 报告）。

## 五、锚纪律（硬前置）

- 12 份 `tests/fixtures/golden_origH<NN>_fingerprint.txt` 是 legacy 基线 `23c226c` 的**冻结指纹**，**禁止重捕获**（**禁止**设 `FCEUX11_MAPPER_B3<X>_CAPTURE`；该变量只用于迁移前一次性捕获）。
- 组级锚门禁 `mapper_b3<a|b|c|d>_anchor_test` 迁移后必须**原样绿**（不改测试、不改 golden）。锚探针**只调公共 Init 符号**（如 `Mapper34_Init` / `UNLKS7012_Init`）⇒ 迁移后这些符号变成 Rust trampoline，探针实际跑 Rust 路径，指纹必须逐字一致。
- 既有 `mapper_p3a..p3d_anchor_test` 也必须保持绿。
- 若发现「必须改锚测试 / 改 golden 才能绿」⇒ 视为**迁移缺陷**，先修实现；确实无法表达则**停下**报告（按 Q1 登记「不迁」需业主逐条确认）。

## 六、门禁（各自 worktree 内必须全绿，缺一不算交付）

```powershell
$env:CARGO_TARGET_DIR = "$PWD\build-agent\cargo"
cmake -S . -B build-agent -G Ninja -DCMAKE_BUILD_TYPE=Release
# ⚠️ 配置后必须验头文件依赖非 0（中文 locale 的 cl /showIncludes 前缀陷阱，见 P2-0 S1）：
ninja -C build-agent -t deps | Select-Object -First 5      # 全是 "#deps 0" ⇒ 修 CL_SHOWINCLUDES_PREFIX 后重配
cmake --build build-agent -j 2                              # 4 worker 并发，机器 12 核 / 15.9 GB ⇒ -j 2
ctest --test-dir build-agent -LE perf                        # 基线 101 项，只增不减
cargo test -p fceux11-mapper --lib                          # 基线 547/0，只增不减
cargo test -p fceux11-formats --lib                         # 171/0
cargo test -p f11qa                                         # 185/0（+ 集成 5/6/4）
& 'C:\Users\ikrx2\AppData\Local\Programs\Python\Python314\python.exe' scripts/license_headers/check.py            # EXIT=0
& 'C:\Users\ikrx2\AppData\Local\Programs\Python\Python314\python.exe' scripts/mapper_audit/gen_unif_board_codes.py --check   # 0 mismatch
& 'C:\Users\ikrx2\AppData\Local\Programs\Python\Python314\python.exe' scripts/mapper_audit/mapper_legacy_audit.py --self-test      # 6/6
```

- 本机 `python` 是 Microsoft Store 存根（退出码 9009）⇒ **必须**用上面那个 Python 3.14 绝对路径。
- `mapper_legacy_audit.py` **全量跑**的退出码 2 是**既有登记项**（Rust 桥入口计入 `only_def`），**不算红**；`--self-test` 必须 6/6。
- **变异测试**：每条新断言 ≥ 1 个变异体，**实跑**（注入 → 红 → 按字节还原 → 绿），交付文档登记注入点与红点；存活的变异体如实登记为覆盖缺口。

## 七、交付物

1. **一个 detached commit**（在自己的 worktree；**不 push、不建分支**）。
2. `docs/plans/agent/P3-3B-<A|B|C|D>.md`：族↔板映射、逐族资源（handler id / cells / plan / 板码）、**共享文件精确增量清单**（每个文件改了哪几行、新值是什么）、门禁读数、变异清单、遗留问题。
3. 回执报告：commit hash、门禁读数、变异数、遗留问题。

## 八、红线

不 push · 不建分支 · 不改版本号 · 不重捕获锚 · 不自捕获指纹 · 不动他族文件 · 不动集成者独占文件 · **需要新 op / 必须动冻结面时停下报告**（不得自行绕过）· 不得用 legacy 岛绕过迁移 · 不得让 handler 表逃过守卫。

## 九、变更记录

| 轮次 | 日期 | 内容 |
|---|---|---|
| r2 | 2027-01-01 | 按只读取证补齐：lib.rs 三处名单 + 每族守卫测试、unif.rs `UNIF_RUST_BOARD_COUNT`/冻结断言、handler 表必须命名 `kReads[]`/`kWrites[]`（否则逃过守卫）、dispatch `an_unclaimed_board_is_a_bad_spec` 的 `spec(99)` 冲突归 worker A、gen 脚本对 `RustInit` trampoline 形态与板码可解析性的要求、unif_load_test 只报告不改。 |
| r1 | 2027-01-01 | P3-3B 派活：12 族 / 21 文件 / 4 worker（沿用 3A 分组）；裁决 sentinel 新区间 630..659（本批 630..634）；handler id 改为桥内常量（不动 plan.rs / build.rs / mapper_rust_exec.cpp）；共享文件只追加；锚冻结；门禁与红线。 |
