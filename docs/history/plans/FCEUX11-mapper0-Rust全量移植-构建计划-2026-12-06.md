# FCEUX11 — mapper 0（NROM）全量移植 Rust · 构建计划

> **STATUS: 已收口（2026-12-07）** —— P0 / P1 / P2 / P3 / P4 全部完成；mapper 0 现在
> **只有 Rust 一份实现**，legacy C++ 已删除。**计划随收口移入 `docs/history/plans/`。**
> 立项期在 `docs/plans/`。
> **业主裁决（2026-12-06）**：① mapper 0 **全面移植**到 Rust（状态机 + WRAM 所有权 +
> 生命周期 + 状态快照，不止"决策层"）；② 过渡期 **C++ 与 Rust 并存**，装载时按后端选择；
> ③ **UNIF 保持等价**——`src/unif.cpp:74-79` 的既有缺陷不在本批修，另立项（§7.1）。
> **坐标口径**：`main` @ `2a148a8`（v2.0.9 收口提交）读码。r1 的事实底座是**零编译读码**；
> **r2（P0）/ r3（P1）已实跑**：Release 构建 + `ctest -LE perf` 55/55 + 十条 Rust 门禁
> 1197/22 + mapper crate 43 条单测与两条变异腿，逐条读数见 §1.10、§3 P0、§3 P1。
> **权威规范**：业主下载的 NESdev 四页（`NROM` / `iNES` / `NES 2.0` / `Mapper` 总表），
> 本地路径 `C:\Users\ikrx2\Desktop\新建文件夹\`。

---

## 〇、定位与范围

| 项 | 内容 | 现状 |
|---|---|---|
| **G1** | mapper 0 的映射语义、WRAM 所有权、生命周期、状态快照全部由 Rust 持有 | 今天全在 `src/boards/datalatch.cpp:140-169` |
| **G2** | 过渡期两套实现**同时在二进制里**，装载时按后端选择，默认 C++ | 今天只有 C++ |
| **G3** | 行为**逐字节等价**：mapper 状态体、存档块、帧输出、电池存档 | 基线已冻结（§1.6） |
| **G4** | 并存期结束后删除 C++ 实现，符号名保留 | 未开工 |

**成功长什么样**：`grep NROMPower` 只剩历史文档；`SDL.MapperBackend=1` 与 `0` 在
175 案 + 12 金标 + 123 矩阵上逐字节一致；新增 4 条变异腿证明新门禁有牙。

**明确排除**：

- **不改任何金标/期望值**：`tests/fixtures/golden_mapper/*.bin`、
  `tests/fixtures/golden_savestate_hashes.json`、`tests/tests.json` 的冻结基线。
  本批出现漂移一律视为**实现错**，不是"更新基线"。
- **不"修正" NES 2.0 下的恒 8K WRAM**（依据见 §1.8）。
- **不做 SFORMAT / 电池存档 / cheat 子系统的 Rust 化**（D3，引擎级重写）。
- **不修 UNIF 缺陷**（§7.1，业主裁决"保持等价"）。
- 不动其它 mapper、不动读热路径、不做性能优化、不改版本号。
- **push / tag / 建分支**：须业主另行明示。

---

## 一、事实底座

### 1.1 分派链（iNES 与 UNIF 两条）

| 环节 | iNES | UNIF |
|---|---|---|
| 解析 + 板级 init | `iNESLoadCore` → `iNES_Init(MapperNo)`（`src/ines_load.cpp:331`）→ `tmp->init(&iNESCart)`（`src/ines_init.cpp:94`） | `UNIFLoadCore` → `InitializeBoard()` → `bmap[x].init(&UNIFCart)`（`src/unif_load.cpp:117`） |
| Cart 工厂 | `create_cart_for_mapper(MapperNo)`（`src/ines.cpp:97`），**有条件**才装 forwarder（`:98-103`） | `create_cart_for_mapper(0)`（`src/unif.cpp:74`），**硬编码 0**，无条件装 forwarder（`:77-79`） |
| Power 实际入口 | forwarder → `on_power()` | forwarder → `on_power()`（**板级 Power 被顶掉**，§7.1） |
| 注册表 | `MapperEntry`（`src/boards/registry.h:64-94`）；mapper 0 的项在 `src/boards/datalatch.cpp:819-826` | 共用同一张表 |

**结论**：符号名不变即可让 `ines_bmap.h:46`、`unif_bmap.h:90/91/92/99/100`、
`registry` 的 `legacy_init` **全部零改动**——这是本计划把 diff 压到最小的关键。

### 1.2 NROM 的完整动作（逐条，`src/boards/datalatch.cpp`）

**init 相位**（`NROM_Init`，:157-169）——共 6 件事，顺序有意义：

1. `WRAMSIZE = 8192`
2. `WRAM_owner = FCEU_gmalloc_unique(8192)`；`WRAM = WRAM_owner.get()`
3. `SetupCartPRGMapping(0x10, WRAM, 8192, 1)`
4. `if (info->battery) info->addSaveGameBuf(WRAM, 8192)`
5. `AddExState(WRAM, 8192, 0, "WRAM")`
6. `info->Power = NROMPower; info->Close = LatchClose`

**power 相位**（`NROMPower`，:140-155）——共 8 个效果：

1. `setprg8r(0x10, 0x6000, 0)`
2. `setprg16(0x8000, ~1)`
3. `setprg16(0xC000, ~0)`
4. `setchr8(0)`
5. `SetReadHandler(0x6000, 0x7FFF, CartBR)`
6. `SetWriteHandler(0x6000, 0x7FFF, CartBW)`
7. `SetReadHandler(0x8000, 0xFFFF, CartBR)`
8. `FCEU_CheatAddRAM(WRAMSIZE >> 10, 0x6000, WRAM)`

`#ifdef DEBUG_MAPPER` 的 `NROMWrite` 不在发布构建里，不移植。

**reset**：无（`on_reset` 空）。**write**：无（NROM 无寄存器）。**close**（`LatchClose`，
:58-61）：释放 WRAM 并把指针置空。

**状态快照**（`NromCart::save_mapper_state`，:640-650）：16 字节 =
`mapper_number` / `mirror_raw()` / `wram_size()` / `battery_wram_size()`，各 u32 LE。
**注意**：后两项来自 **iNES 头**，不是"实际分配的 8192"——这个怪癖必须保留。

**🔴 WRAM 初值不由分配器决定（P1 实测新发现，r3）**：`FCEU_gmalloc` 走
`FCEU_MemoryRand(ptr, size, /*default_zero=*/true)`（`src/utils/memory.cpp:82-93` →
`src/fceu.cpp:995-1027`），实际字节取决于 `RAMInitOption`：

| `RAMInitOption` | 初值 |
|---|---|
| 0（默认） | 全 `0x00`（`default_zero=true` 分支） |
| 1 | 全 `0xFF` |
| 2 | 全 `0x00` |
| 3 | `xoroshiro128plus_next()` 逐字节（依赖 `RAMInitSeed`，`fceu.cpp:951-993`） |

⇒ **Rust 侧"零初始化即等价"只在 option 0/2 下成立**。因此本计划的分工是：
**Rust 拥有分配与生命周期，初始化图案仍由 C++ 用 `FCEU_MemoryRand` 填**
（保持"初值只有一份真相"）。这条必须在 P2 的执行器里落地，并在 P3 的 A/B 里
显式覆盖 `RAMInitOption = 1` 与 `3`（见 R8）。

### 1.3 handler ABI 与读路径

- `typedef void (*writefunc)(uint32 A, uint8 V);` / `typedef uint8 (*readfunc)(uint32 A);`
  （`src/types.h:89-90`）——C ABI，跨语言无障碍。
- 读热路径**不需要 Rust**：175 个 board 文件里 **113 个**把整个 `$8000-$FFFF` 交给
  共享的 C++ `CartBR`，只有约 15 个装自定义读函数（实测）。NROM 属于前者。
- 因此本计划的 Rust 只出现在**装载期与写路径**（NROM 甚至没有写路径）。

### 1.4 注册契约与相位陷阱（**r4 更正：后果比 r1 写的小**）

- `CartInfo::addSaveGameBuf` 在 **`cart_obj` 非空时会转投 `Cart` 对象**
  （`src/cart.h:74-83`）。
- 而 `Cart::addSaveGameBuf` **会双写回 `currCartInfo->SaveGame`**
  （`src/cart_class.cpp:229-238`，注释明说"让旧的 FCEU_SaveGameSave /
  FCEU_LoadGameSave / FCEU_ClearGameSave 继续工作"）。
- 而 factory 是在板级 init **之后**才装 `cart_obj` 的（`src/ines.cpp:97`）。

⇒ **登记相位决定的是"落进哪些容器"，不是"电池会不会丢"**：

| 登记时机 | `CartInfo::SaveGame` | `Cart::save_games_` | 电池文件 |
|---|---|---|---|
| init（`cart_obj == null`，legacy 与本批 Rust 都是这一档） | 1 条 | 0 条 | 正常写 |
| power（`cart_obj != null`） | 1 条（双写） | 1 条 | **仍然正常写** |

**r1 的原判「挪到 power ⇒ 电池存档永远不写、且不报错」是错的**——`FCEU_SaveGameSave`
读的 `CartInfo::SaveGame` 在两种相位下都有条目。真实差异是：
① 与 legacy 的容器状态不再一致（parity 破了）；
② `Cart::save_battery` / `clear_battery` 会看到一个 legacy 从未有过的缓冲区。
**严重度因此从「高」降为「中」**，但**约束不变**：登记仍留在 init 相位，锁也仍然是
`mapper0_phase_test`（它断言的是两个容器的**条数**，不是"文件写没写"）。

**这条更正是 M4 变异腿实跑逼出来的**（2026-12-06）：把登记挪进 `Mapper0RustPower`
后，相位锁 **13 passed / 1 failed**，红的是「`Cart::save_games()` 应为空」，
而 `CartInfo::SaveGame` 那条**照旧通过**——正是双写导致的。

### 1.5 释放顺序（安全，但必须保持）

`GI_CLOSE` 顺序是 **先 `FCEU_SaveGameSave` 再 `Close`**（`src/ines_gi.cpp:76-80`；
UNIF 同款 `src/unif.cpp:55-57`）。⇒ 在 `on_close` 里释放 Rust 持有的 WRAM 不会 UAF。
**Rust 不得在更早的时机释放**（如 `on_reset`、`on_save_pre`）。

### 1.6 门禁与预言机（现成，全部冻结）

| 门禁 | 规模 | 位置/备注 |
|---|---|---|
| mapper byte-diff | 表注释原文 **175 案**（`mapper_byte_diff_rust_smoke` 实跑 8.39 s 通过），每案一份 `.bin` 金标 | `src/rust/crates/f11qa/src/runner/mapper_byte_diff.rs:48-59`；缺金标 → SKIP（`:15`） |
| nrom 状态金标 | 16 字节 | `tests/fixtures/golden_mapper/nrom.bin`（存在） |
| 存档金标 | **12 张**，nrom = `2de27f7153279bde10da9fa200bca569` | `tests/fixtures/golden_savestate_hashes.json` |
| F11QA 矩阵 | **123 案**，冻结基线 + `pass_to_fail` 统计 | `tests/tests.json`；`total_min=120` |
| ctest | **55/55 实测**（2026-12-06，Release，Ninja + MSVC 19.51，20.11 s） | `ctest -LE perf`；**不要**用全量 `ctest`（§7.5） |
| Rust 门禁 | **1197 passed / 22 ignored / 0 failed**（十条命令，实测） | 见 §1.10 的逐条读数 |
| 映射探针 | `kagami_bridge_save_mapper_state`（`src/f11qa_bridge.cpp:346`）+ load/emulate/read | A/B 测试直接复用 |

### 1.7 Rust 侧构建契约（含两个已踩过的坑）

- `src/rust/build.rs` **逐 crate** 跑 cbindgen 再合并进 `fceux11_rust.h`；新 crate 必须
  同时加"生成目标 + 合并 + `rerun-if-changed`"三处，否则符号在 `.lib` 里、头文件里没有。
- 生成头被**两个 cargo target 目录共用**（`AGENTS.md` 坑 10）⇒ 可能一边重生成一边留旧，
  验收必须查 `dumpbin /linkermember:1` 的符号计数，不能只看编译通过。
- **R14 教训**：rustc 1.96 fat LTO 无法加载"夹在根与大依赖之间的薄 rlib"的 bitcode。
  本计划的新 crate 是**叶子**（零依赖），预期不受影响——但这是**未实测**项，P0 先验。
- **native-static-libs** 已接线（`src/rust/CMakeLists.txt` 末尾，Windows 加
  `synchronization`）；新 crate 不引入原生库，预期零增量。
- Rust 锁测试共 **10 条命令**已在 CI（`AGENTS.md` 记录）；新 crate 的测试**必须**加进
  `.github/workflows/f11qa.yml` 的那份手工清单（它不会自动发现新 crate）。

### 1.8 权威规范基线（parity-first 的依据）

| NROM 权威事实（NESdev） | 本仓实现 | 判定 | 移植处置 |
|---|---|---|---|
| **无任何寄存器**（"Registers: None"） | 不装写处理器 | 一致 | 不移植写语义 |
| PRG-RAM 仅 Family BASIC（2K/4K）；**iNES byte8 = 0 ⇒ 8 KB**（"Value 0 infers 8 KB for compatibility"）；多数模拟器有电池时映射 8K | 恒分配 8192、恒映射 `$6000-$7FFF` | iNES 1.0 下**合法**；NES 2.0 byte10=0 时是**兼容偏差** | **保留"恒 8K"**，本批不修 |
| NROM-128：`$C000` 镜像 `$8000-$BFFF` | `setprg16(0xC000,~0)` + `prg_mask16_[0]=0`（`src/bus.cpp:418-427`） | 一致 | 保留**完全相同的调用形状** |
| 镜像由焊盘固定，mapper 不参与 | 全 mapper 不调 `setmirror` | 一致 | 不新增 mirror 写入 |
| 有 bus conflict，但无寄存器 ⇒ 软件无感 | 无 bus-conflict 逻辑 | 一致 | 不新增 |
| CHR 8K 固定；CHR-RAM 由装载器处理 | `iNES_Init` 做 `SetupCartCHRMapping`，Power 只 `setchr8(0)` | 一致 | 保留 |

**语料事实**：`tests/fixtures/mapper_nrom.nes` 头为 `4E 45 53 1A 01 00 00 …`
（16KB PRG、CHR-RAM、byte8=0）；`nestest.nes` 为 `01 01`（16KB PRG + 8KB CHR）。
`ines-correct.h` 里有 **6 条 CRC 被修正为 mapper 0** 的条目（卡带不在仓内，不能当门禁语料）。

### 1.9 语料强度（诚实评估）

- `mapper_nrom.nes` 是 16,400 字节的空壳，`golden_hashes.json` 里 nrom 的 60 帧哈希
  **全部等于 `2072644093`** ⇒ 帧哈希对该 fixture **无区分度**。
- 仓内唯一非空壳的 NROM fixture 是 `nestest.nes`（24,592 字节），且**它是有区分度的**：
  `golden_hashes.json` 的 `nestest` 项第 4 帧起哈希从 `2072644093` 变为
  `1785016444` → `632066529`，可作为双载 A/B 的帧级预言机。
- **矩阵语料已实测（r2）**：79 个 `rom-suite` 案，逐个取 iNES 头（HTTP Range，镜像
  `Laffinty/f11qa-rom-mirror`）⇒ **55 个头可读，其中 30 个是 mapper 0**；
  其余 24 个未取到（23 个 404 + 1 个 `.fds` 不是 iNES）。⇒ **NROM 真实语料 ≥ 30 案**，
  远超"只有 nestest"的旧判断：blargg cpu/ppu/apu、bisqwit、tepples、NEStress、
  damianyerrick、quietust、rahsennor 都在其中。
- 30 这个数是**下界**：24 条未读到的用例里仍可能有 NROM（§7.5 登记镜像路径漂移）。

### 1.10 P0 实测读数（2026-12-06，本机）

| crate | passed | ignored | 命令 |
|---|---|---|---|
| fceux11-rust | 303 | 20 | `--no-default-features --features gba --lib` |
| gba-core | 249 | 2 | `--lib` |
| fceux11-debug | 94 | 0 | `--lib` |
| fceux11-media | 52 | 0 | `--lib` |
| fceux11-formats | 160 | 0 | `--lib` |
| fceux11-utils | 51 | 0 | `--lib` |
| fceux11-lua | 54 | 0 | `--lib` |
| fceux11-core | 33 | 0 | `--lib` |
| f11qa | 184 + 15 集成 | 0 | `--lib` / `--tests`（5+6+4） |
| fceux11-rom-tests | 2 | 0 | `--lib` |
| **合计** | **1197** | **22** | 与 `AGENTS.md` 记录逐字一致 |

⚠️ **读数陷阱（本批实测）**：`cargo test -p X` **不带 `--lib`** 时，输出的最后一行
`test result:` 常常来自 doctest（0 条）⇒ 会把 `fceux11-media`（52）、`f11qa`（199）、
`fceux11-rom-tests`（2）误读成 **0**。**门禁读数必须按 target 拆开统计**，不要取最后一行。

---

## 二、目标架构（D2）

### 2.1 单向依赖

```
Rust core（纯状态机，零依赖）
   └─ 产出 MappingPlan（一串效果）
        └─ C++ 执行器（唯一可以写 Bus 的地方）
             └─ Bus / 引擎注册接口
```

**Rust 不回调 C++、不持有函数指针、不参与读热路径。** 这样 panic、重入、
调用约定三类风险在结构上被消掉；Rust 侧可以纯单测（`cargo test` 不需要引擎）。

### 2.2 Rust C ABI（新 crate `crates/fceux11-mapper`）

> **r3 修订（P1 落地后的实际 ABI）**：① `Mapper0Spec` 增加 `mapper_number`（16 字节状态体
> 首字段就是它，UNIF 路径也报自己的号）；② `Plan.ops` 用**字面量 16** 而非 `MAX_PLAN_OPS`
> 常量——原因见 §7.5.4（合并头会丢 `#define`）；③ `ABI_REVISION = 2`。

```rust
#[repr(C)]
pub struct Mapper0Spec {
    pub mapper_number: u32,  // r3 新增：状态体首字段
    pub prg_banks_16k: u32,  // ROM_size（16K 单位）
    pub chr_banks_8k: u32,   // VROM_size（8K 单位）
    pub mirror: u32,         // CartInfo.mirror 原值
    pub battery: u8,
    pub ines2: u8,
    pub submapper: u8,
    pub _pad: u8,
    pub wram_size_hdr: i32,  // 头字段原值，仅用于 16 字节状态体
    pub bat_wram_hdr: i32,
}

#[repr(C)]
pub struct Mapper0Init {     // 24 字节
    pub ctx: *mut Mapper0Ctx, // 不透明
    pub wram: *mut u8,        // 一次性分配，永不移交所有权
    pub wram_len: u32,        // 恒 8192
    pub battery: u8,
    pub _pad: [u8; 3],
}

#[repr(C)]
pub struct PlanOp { pub kind: u8, pub aux: u8, pub _pad: u16, pub a: u32, pub b: u32 }  // 12 字节

#[repr(C)]
pub struct Plan { pub len: u32, pub ops: [PlanOp; 16] }  // 196 字节；NROM 用 8 条

extern "C" {
    fn fceux11_mapper0_probe() -> u32;                                            // P0
    fn fceux11_mapper0_create(spec: *const Mapper0Spec, out: *mut Mapper0Init) -> i32;
    fn fceux11_mapper0_power(ctx: *mut Mapper0Ctx, plan: *mut Plan) -> i32;
    fn fceux11_mapper0_write(ctx: *mut Mapper0Ctx, addr: u32, val: u8, plan: *mut Plan) -> i32;
    fn fceux11_mapper0_close(ctx: *mut Mapper0Ctx);
    fn fceux11_mapper0_snapshot(ctx: *const Mapper0Ctx, dst: *mut u8, cap: u32) -> u32;
}
```

**错误码（冻结）**：`0` 成功；`-1` 空指针；`-2` spec 非法（`prg_banks_16k == 0`）；
`-3` 上下文已关闭 / 状态非法；`-4` 计划已满（**拒绝截断**）。

`Mapper0Ctx` 在 ABI 上**不透明**（Rust 侧私有结构，C 侧只持有指针）；C++ 不知道它的布局，
也不许解引用。这是"状态只在 Rust 里"的可执行表述。

`fceux11_mapper0_write` 对本批恒返回 `len = 0`——**保留这个入口**是为了下一位 mapper
不必改 ABI；它同时是"NROM 没有寄存器"的可执行断言。

### 2.3 计划 op 表（C++ 执行器唯一认识的语言）

| kind | 名称 | a | b | aux |
|---|---|---|---|---|
| 1 | SETPRG8 | addr | bank | — |
| 2 | SETPRG8R | addr | bank | chip |
| 3 | SETPRG16 | addr | bank | — |
| 4 | SETPRG32 | addr | bank | — |
| 5 | SETCHR1 | addr | bank | — |
| 6 | SETCHR4 | addr | bank | — |
| 7 | SETCHR8 | — | bank | — |
| 8 | SETMIRROR | mode | — | — |
| 9 | SETMIRRORW | a | b | c,d 打包后续扩展 |
| 10 | SETNTAMEM | addr | ram | — |
| 11 | INSTALL_READ | start | end | handler id（0=CartBR） |
| 12 | INSTALL_WRITE | start | end | handler id（0=CartBW） |
| 13 | CHEAT_RAM | pages | addr | — |

未知 `kind` / 未知 handler id ⇒ 执行器**硬失败**（返回错误码、装载失败），
不允许"跳过未知项"。

### 2.4 后端开关

- 配置项：`SDL.MapperBackend`（`src/drivers/Qt/config.cpp`，`addOption`），
  `0 = cxx`（默认）、`1 = rust`。
- 测试覆盖：环境变量 `FCEUX11_MAPPER_BACKEND=0|1`，在**装载时**读一次并快照；
  init 与 factory **必须读同一个快照**（否则会 init 走一套、power 走另一套）。
- P4 之后：mapper 0 的 cxx 分支编译期消失，开关只对"尚未移植的 mapper"有意义
  （以 per-number 表为准）。

### 2.5 状态与存档映射

- WRAM 由 Rust `Box<[u8; 8192]>` 持有，**一次分配、地址稳定、close 时释放**；
  C++ 只拿裸指针去 `SetupCartPRGMapping` / `AddExState` / `addSaveGameBuf`。
- 存档块：**同名同长同序**——`"WRAM"`，8192，首块；不新增块、不改顺序。
  NROM 没有寄存器块，所以"顺序"在本批只有一个元素，风险最低。
- 16 字节 mapper 状态体由 `fceux11_mapper0_snapshot` 产出，内容与 `:640-650` 逐字段一致。

### 2.6 错误处理

Rust 返回 `i32`（0 = ok，负 = 错误）。C++ trampoline 在拿到错误时
**让装载失败并打印原因**，不做静默降级到 C++（并存期静默降级会掩盖缺陷）。
`release` 是 `panic = "abort"`，Rust 侧禁止对 ROM 数据 `unwrap`。

---

## 三、阶段编排

### P0 · 构建骨架 + 基线固化（不写业务）

1. 先建 Release 构建（当前工作区**无 `build/`**），复测并**回写**：`ctest -LE perf` 实际条数、
   10 条 Rust 门禁读数、175 案 byte-diff 的 PASS/SKIP 明细、矩阵 `pass_to_fail`。
2. 统计矩阵里 NROM 用例条数，回写 §1.9。
3. 新叶子 crate `crates/fceux11-mapper`，只放一个 `fceux11_mapper0_probe()`；接
   `build.rs`（生成 + 合并 + rerun）、CMake 自动拾取（`GLOB_RECURSE CONFIGURE_DEPENDS`
   已覆盖 `crates/*.rs`）。
4. 验：构建 EXIT=0；`dumpbin /linkermember:1` 含新符号；`fceux11_rust.h` 含声明；
   `cargo test -p fceux11-mapper` 可跑；ctest 与 P0.1 基线**逐项相同**。

**出口判据**：R14/LTO 风险有结论（能链 = 继续；不能链 = 退到根 crate 模块
`src/rust/src/mapper/` 再试一次，两者都失败 → 触发 K1）。

**✅ P0 完成（2026-12-06，r2）**：

| 判据 | 实测 |
|---|---|
| Release 构建 | EXIT=0；1237 个目标；Rust 静态库首编 **1 m 19 s**；vcpkg 依赖从本机缓存还原 18 s；configure 57 s |
| `ctest -LE perf` | **55/55**，20.11 s |
| Rust 十条门禁 | **1197 passed / 22 ignored / 0 failed**（§1.10 逐条） |
| 新 crate | `crates/fceux11-mapper`：**零依赖**，2 条单测，`cargo test` 全绿 |
| 生成头 | `src/rust/fceux11_rust.h` 含 `uint32_t fceux11_mapper0_probe(void);` |
| `.lib` 符号 | `dumpbin /linkermember:1` 命中 `fceux11_mapper0_probe`；`gba_*` 仍 **34**（头/库未失步） |
| **K1** | **不触发** —— 无依赖叶子 crate 在 fat LTO 下**能**把 `#[no_mangle]` 带进 staticlib |

⇒ **P1 可以直接把 ABI 写在新 crate 里**，不需要退回根 crate 模块。但 C++ 侧要引用的
每个符号仍必须由根 crate 可达（本批用 `pub use fceux11_mapper;` 达成），这条要写进 P1 的守卫。

### P1 · Rust core + 纯单测（不接引擎）

- `nrom.rs`：`create/power/write/close/snapshot` 的状态机；`plan.rs`：op 表与编码。
- 单测（不依赖引擎，≥ 12 条）：spec→判定；power 计划逐 op 断言（8 条，含
  `~1`/`~0` 的 u32 取反）；`write` 恒空计划；16 字节快照逐字段；非法 spec 的错误码；
  `close` 后 `ctx` 置空（`Option` 或 null 断言）。
- **变异腿**（在 Rust 侧改一行，`cargo test` 必红）：M1 把 `SETPRG16 0xC000` 改成
  `SETPRG8`；M2 把 `SETCHR8` 的 bank 改成 1。

**出口判据**：`cargo test -p fceux11-mapper` 全绿；两条变异腿红后还原复绿。

**✅ P1 完成（2026-12-06，r3）**：

| 判据 | 实测 |
|---|---|
| `cargo test -p fceux11-mapper --lib` | **43 passed / 0 failed**（计划要求 ≥12） |
| CI 形态 `--all-targets` | 同上 43/0，已加进 `.github/workflows/f11qa.yml` 的 dependency-crates 清单（G-3） |
| 零依赖 | `Cargo.toml` 的 `[dependencies]` 为空；一条单测直接断言这一点 |
| 变异腿 **M1**（`SETPRG16 $C000` → `SETPRG8`） | **红**：仅 `power_op1_and_op2_are_the_two_16k_prg_windows` 失败（41 passed / 1 failed，exit 101） |
| 变异腿 **M2**（`SETCHR8` bank 0 → 1） | **红**：仅 `power_op3_is_setchr8_bank_zero` 失败（41 / 1，exit 101） |
| 还原 | **43/43 复绿** |
| 六个 ABI 符号进 `.lib` | `probe / create / power / write / close / snapshot` 全部命中；`gba_*` 仍 **34** |
| 生成头 | 含 6 个函数声明 + `Mapper0Spec` / `Mapper0Init` / `PlanOp` / `Plan` 四个结构体，`ops[16]` 为字面量 |

**结构**（4 个模块，全部无依赖）：

| 模块 | 内容 |
|---|---|
| `plan.rs` | 13 个 op 编号（冻结）+ `PlanOp`（12 字节）+ 定长 `Plan`（196 字节）；满则拒绝，不截断 |
| `nrom.rs` | spec 校验、WRAM 所有权、power 8 条 op、`write` 恒空计划、16 字节快照 |
| `state.rs` | 16 字节状态体的 LE 编解码；短缓冲**不写**（避免与短金标假性相等） |
| `ffi.rs` | 6 个 `extern "C"` + 所有权规则；全部自检空指针、返回错误码、**不 panic** |

**P1 期间发现并处理的两件事**：

1. **WRAM 初值**（§1.2 末）：不是恒 0 ⇒ 初始化图案留在 C++（R8）。
2. **合并头丢 `#define`**（§7.5.4）：`Plan.ops` 因此改用字面量 16。

### P2 · C++ 执行器 + trampoline + 开关（默认仍是 C++）

- 新 `src/mapper0_rust.{h,cpp}`：
  - `void NROM_Init(CartInfo*)` —— **保留符号**的 trampoline，按 §2.4 装载期快照分派；
  - `NromInitLegacy(CartInfo*)` / `NromPowerLegacy()` —— 原 C++ 函数体搬来选择，
    包在 `#if FCEUX11_MAPPER0_LEGACY`（P2/P3 期间默认 ON）；
  - `Mapper0RustPower()` / `Mapper0RustClose()` —— rust 相位 thunk；
  - `class RustNromCart : public Mapper` —— `on_power/on_reset/on_close/save_mapper_state`；
  - `apply_plan()` —— §2.3 的执行器。
- `src/boards/datalatch.cpp`：删掉 `NROMPower`(:140-155) / `NROM_Init`(:157-169) 的**定义**；
  `NromCart::on_power`(:627-634) 改为调 `NromPowerLegacy()`（在 `mapper0_rust.h` 声明）；
  `kNromRegister`(:819-826) 的 factory → `backend==rust ? RustNromCart : NromCart`。
  两套实现**同时在二进制里**，这就是"并行启用"的字面实现。
  ⚠️ `LatchClose`/`Latch_Init`/`WRAM`/`WRAMSIZE` 等文件级静态仍被 UNROM/CNROM 等族使用，
  **本阶段一个都不许删**。
- `src/drivers/Qt/config.cpp` 加 `SDL.MapperBackend`；`src/f11qa_bridge.cpp` 加
  `kagami_bridge_set_mapper_backend(int)` 与 `kagami_bridge_mapping_signature(uint32_t*, uint32_t)`
  （32 个 PRG 页 + 8 个 VPage 页的 `(kind, offset)` 描述符，用于跨装载比较）。
- 新增 ctest `mapper0_phase_test`：断言 init 相位调用 `addSaveGameBuf` 时
  `currCartInfo->cart_obj == nullptr`，且条目落在 `CartInfo.SaveGame`（§1.4 的锁）。

**出口判据**：`backend=0`（默认）下，P0.1 的基线**逐项零漂移**——这是"并存本身没有副作用"
的证明；且默认值必须是 0（一条配置断言锁住）。

**P2 出口判据实测（2026-12-06）**：

| 判据 | 结果 |
|---|---|
| 默认后端 = 0 | ✅ `mapper0_phase_test` leg6 断言 |
| `backend=0` 基线零漂移 | ✅ `ctest -LE perf` **56/56**（55 基线 + 新增 1 项），26.36 s |
| 新测试 `mapper0_phase_test` | ✅ **14 项断言全绿**（0.11 s） |
| 变异腿 **M4**（登记挪到 power） | ✅ **红**（13 passed / 1 failed），还原后复绿 |
| 变异腿 M1/M2（P1） | 已在 P1 闭合 |

**M4 的一个副产品**：它逼出了 §1.4 的更正——`Cart::addSaveGameBuf` 双写，所以
"电池丢失"并不成立，真实差异是容器状态。**这正是变异腿的价值**：如果只跑绿测，
这条错误结论会一直留在计划里。

**P2 实施时的四处偏离（r4，均已落地并说明理由）**：

| # | 计划原写 | 实际做法 | 理由 |
|---|---|---|---|
| D-1 | legacy 函数体**搬进** `mapper0_rust.cpp` 的 `#if` | legacy 体**留在** `datalatch.cpp`（改名 `NromInitLegacy` / `NromPowerLegacy`，同样包在 `#if FCEUX11_MAPPER0_LEGACY`） | 它们用 `datalatch.cpp` 的 `WRAM` / `WRAM_owner` / `WRAMSIZE` 文件级静态，而 UNROM/CNROM/ANROM/CPROM 也用；搬走要么复制状态、要么改共享面，风险远大于收益。效果等价：两套实现同时在二进制里，P4 一并删 |
| D-2 | §1.5「在 `on_close` 里释放 Rust 持有的 WRAM」 | `Mapper0RustClose` / `RustNromCart::on_close` **不释放**，改由下一次 `NROM_Init` 释放上一个 ctx | ① 有 cart 对象时 forwarder 覆盖 `info->Close`，legacy 的 `LatchClose` **本来就不跑**（WRAM 活到下次 init）；② `FCEU_CheatAddRAM` 把裸指针交给了 cheat 表，close 时释放会留下悬空指针。**与 legacy 逐字等价的生命周期**优先 |
| D-3 | spec 的 bank 数取 `ROM_size` / `VROM_size` | 取 `g_bus.prg_size()[0]` / `chr_size()[0]`，并**向上取整**到 16K/8K | UNIF 装载器从不设 `ROM_size`（`unif_load.cpp:148` 直接 `SetupCartPRGMapping(i,…)`），且 PRG 芯片可能小于 16K（`:142-143` 夹到 2048）。用 iNES 全局会让 UNIF NROM 因 `prg_banks_16k == 0` 被判非法——那是**回归** |
| D-4 | 「Rust 出错 ⇒ 装载失败」 | `ines_init.cpp:94` 与 `unif_load.cpp:117` 各加一行 `if (fceu11::mapper_init_failed()) return 1;` | 板级 init 返回 `void`，不加这两行就无法把失败传出去；否则只能静默降级（§2.6 明令禁止） |

**另有一处收紧**：环境变量 `FCEUX11_MAPPER_BACKEND` **优先于** `SDL.MapperBackend`
（`set_mapper_backend` 里再解析一次 env）。理由：无头测试必须能强制后端，而驱动的配置在
测试里不加载。

**P2 新增/改动的文件**：`src/mapper0_rust.{h,cpp}`（新，唯一 C ABI 调用点）、
`src/boards/datalatch.cpp`、`src/ines_init.cpp`、`src/unif_load.cpp`、
`src/CMakeLists.txt`、`src/f11qa_bridge.{h,cpp}`、`src/drivers/Qt/{config,fceuWrapper}.cpp`、
`tests/f11qa/boards/mapper0_phase_test.cpp`（新）、`tests/CMakeLists.txt`。

### P3 · 双载 A/B 验收

- 新增 ctest `mapper0_backend_ab_test`：同一语料分别在 `backend=0` 与 `backend=1`
  下装载 → 跑 N 帧 → 取五个互相独立的探针 → 逐项比较。语料：`mapper_nrom.nes`
  （60 帧）与 `nestest.nes`（120 帧），**每个语料跑 `RAMInitOption = 0/1/2/3` 四档**。
- `backend=1` 跑全量：175 案 byte-diff、12 张存档金标、123 案矩阵。
- **变异腿**（引擎侧）：M3 把 WRAM 注册尺寸从 8192 改成 4096；M4 把电池登记挪到
  `on_power`（`mapper0_phase_test` 必红）；**M5 去掉 Rust 侧的 `FCEU_MemoryRand` 填充**
  （R8 的关键腿，P3 新增）。

**✅ P3 完成（2026-12-06，r5）**：

| 判据 | 结果 |
|---|---|
| `mapper0_backend_ab_test` | **64 passed / 0 failed**（2 语料 × 4 档 × 8 项断言） |
| 默认后端全量门禁 | `ctest -LE perf` **57/57** |
| **`backend=1` 全量门禁** | `ctest -LE perf` **57/57**（含 175 案 byte-diff、存档回归、ROM 回归、blargg） |
| 变异腿 **M3**（WRAM 尺寸 4096） | ✅ **红 46/18**——存档长度精确差 4096 字节（87536→83440、79336→75240） |
| 变异腿 **M5**（去掉 WRAM 填充） | ✅ **红 56/8**——失败**只在 `RAMInitOption = 1` 与 `3`** |
| 变异腿 M4 | 已在 P2 闭合（13/1） |

**M5 的读法**：option 0 与 2 仍绿，因为 Rust 的零初始化恰好等于这两档的填充图案。
**只跑默认档会完全漏掉这一类缺陷**——这就是 P3 必须跑齐四档的理由（R8 由此闭合）。

**P3 期间修掉的三个测试/工具缺陷（都是我自己的，不是移植差异）**：

1. **顺序双载的 PRNG 状态不对等**：`PowerNES` 在板级 init **之后**才播种
   （`fceu.cpp:1036-1044`），而 WRAM 在 init 期填充 ⇒ 第一次与第二次装载的
   `RAMInitOption=3` 初值必然不同。修法：每次装载前显式
   `xoroshiro128plus_seed(RAMInitSeed)`，并置 `disableBatteryLoading=1` 阻止重新播种。
2. **"进程内第一次装载" vs "第二次"不对等**：legacy 先跑、rust 后跑，任何装载未完全
   重置的状态都会造成假红。修法：每次运行独立 `Kill()` + `Initialize()` + 无头配方
   （`nes_shm` / 输入置 `SI_NONE` / 关状态录制器）。
3. **P2 的 `kagami_bridge_mapping_signature` 在结构上是错的**：CPU 页指针是**带偏置**的
   （`page_[i] + (i<<11)` 才是真实基址，见 `Bus::direct_read`），而 `VPage[]` 混用两种
   约定（`reset_mapping`/`setchr1`/`setchr4` 带偏置、`setchr8` **不带**）⇒ 按芯片范围
   分类会把"每次分配不同的地址"当成映射差异。**该函数已删除**（连同头文件声明），
   A/B 改用**内容级**探针：经 `ARead` 读 `$8000-$FFFF` 与 `$6000-$7FFF`。

**五个探针**：逐帧缓冲哈希（256×240）、经总线读的 WRAM、PRG 窗口内容、16 字节 mapper
状态体、`FCEUSS_SaveMS` 到内存的存档哈希。

**P3 新增/改动**：`tests/f11qa/boards/mapper0_backend_ab_test.cpp`（新）、
`tests/CMakeLists.txt`、`src/f11qa_bridge.{h,cpp}`（删签名函数）。


### P4 · 删除 C++ 实现（单独提交，可回滚）

- 删 `#if FCEUX11_MAPPER0_LEGACY` 整段（`NromPowerLegacy` / `NromInitLegacy`）、
  `NromCart` 与 `kNromRegister` 里的 legacy 分支、`DEBUG_MAPPER` 段；
  `NROM_Init` 只留 rust 一条路径，`SDL.MapperBackend` 对 mapper 0 失去 `0` 的含义。
  ⚠️ `LatchClose`/`Latch_Init`/`WRAM` 等文件级静态仍被 UNROM/CNROM 等族使用，**不许删**。
- 文档：`docs/tech/cartridge.md` 的 mapper 0 段改述；`AGENTS.md` 代码地图补 `fceux11-mapper`。
- **出口判据**：删除后 §四 全部门禁仍绿；mapper 0 的 legacy 实现符号在 `src/` 下清零。

**✅ P4 完成（2026-12-07，r6）**：

| 判据 | 结果 |
|---|---|
| 删掉的代码 | `NromInitLegacy` / `NromPowerLegacy` / `NromCart` / `src/boards/nrom_cart.h` / `DEBUG_MAPPER` 段 |
| 删掉的后端开关 | `SDL.MapperBackend`（config + driver 读取）、`FCEUX11_MAPPER_BACKEND`、bridge 的 `set/get_mapper_backend`、`fceu11::mapper_backend()` |
| 保留 | `NROM_Init` 符号（loader 表零改动）、`LatchClose`/`Latch_Init`/`WRAM`/`WRAMSIZE`（UNROM 族在用） |
| **预言机形态变更** | parity 预言机从"活着的另一实现"变成**冻结的指纹**：`tests/fixtures/golden_mapper0_fingerprint.json`（2026-12-06 从 legacy 捕获），`mapper0_golden_test` 逐项比对 |
| 门禁 | `ctest -LE perf` **57/57** |
| 变异腿 **M5**（去掉 WRAM 填充） | ✅ 在 golden 测试上复验：**红 56/8**（失败只在 option 1 与 3） |
| 变异腿 **M3**（WRAM 尺寸 4096） | ✅ 在 golden 测试上复验：**红 46/18**（存档长度精确差 4096） |
| 变异腿 M4（登记挪到 power） | ✅ 在 `mapper0_phase_test` 上仍红（13/1，P2 闭合） |
| legacy 符号清零 | ✅ `src/` 下已无 mapper 0 的 legacy 实现（仅剩注释里的历史说明；`famicombox.cpp` 的 `SSSNROMPower` 属 FamicomBox 板，与 mapper 0 无关） |

**出口判据的措辞更正**：r1 写的是 `grep -rn NROMPower src/` 为空——**字面不可能为空**
（`famicombox.cpp` 的 `SSSNROMPower` 是另一块板）。真实判据是"mapper 0 的 legacy 实现符号
在 `src/` 下清零"，已按此复核。

**P4 新增/改动**：`tests/fixtures/golden_mapper0_fingerprint.json`（新）、
`tests/f11qa/boards/mapper0_golden_test.cpp`（新，取代 P3 的 A/B 测试）、
`tests/f11qa/boards/mapper0_phase_test.cpp`（改为单后端）、`tests/CMakeLists.txt`、
`src/boards/datalatch.cpp`、`src/boards/nrom_cart.h`（**删除**）、`src/cart_class.cpp`、
`src/mapper0_rust.{h,cpp}`、`src/f11qa_bridge.{h,cpp}`、`src/drivers/Qt/{config,fceuWrapper}.cpp`、
`CHANGELOG.md`、`AGENTS.md`。


---

## 四、门禁与验收（P3/P4 的放行条件）

| # | 门禁 | 判据 |
|---|---|---|
| G-1 | Release 构建 | EXIT=0，与 CI 同参数（`--features direct-adapter,gba`） |
| G-2 | `ctest -LE perf` | 全绿，条数 = P0 基线 + 新增（新增 2 项：`mapper0_phase_test`、`mapper0_golden_test`；P3 的 `mapper0_backend_ab_test` 在 P4 被 golden 测试取代） |
| G-3 | `cargo test -p fceux11-mapper` | 全绿，且已加入 `.github/workflows/f11qa.yml` 的 Rust 清单 |
| G-4 | 既有 10 条 Rust 门禁 | 全绿，读数与 P0 逐字一致 |
| G-5 | 175 案 byte-diff（`backend=1`） | 全部 PASS；`nrom` 的 `.bin` **逐字节一致**；SKIP 数与 P0 相同 |
| G-6 | 12 张存档金标 | **零漂移**（nrom `2de27f71…` 不变） |
| G-7 | 123 案矩阵（`backend=1`） | `pass_to_fail = 0` **且** `fail_to_pass = 0` |
| G-8 | 双载 A/B | 两个 fixture 的 state / signature / 帧哈希 / 存档哈希**逐项相同** |
| G-9 | `backend=0` 回归 | 与 P0 基线逐字节一致（并存无副作用） |
| G-10 | 变异腿 M1–M4 | 各自红、还原全绿 |

**硬规则**：任何一条漂移都按"实现错"处理；**禁止**用更新金标/期望值来放行。

---

## 五、反向守卫（防回潮，与代码同提交）

1. **删除守卫**（P4）：`scripts/check_mapper0_no_cpp.py`（并入既有 Python 静态检查家族）——
   `src/` 下不得再出现 `NROMPower`，且 mapper 0 的映射调用只允许出现在
   `mapper0_rust.cpp` 的执行器里。
2. **相位守卫**：`mapper0_phase_test` 永驻——init 相位必须早于 `cart_obj` 安装。
3. **默认后端守卫**：P2/P3 期间默认值必须是 `0`，用一条断言锁住；P4 一起删。
4. **ABI 漂移守卫**：`the_mapper0_c_abi_is_declared_for_every_export`（仿
   `src/gba/ffi.rs` 的做法）——Rust 导出与 `fceux11_rust.h` 声明数量一致。
5. **字节守卫**：16 字节 state + `"WRAM"` 块的长度/名字/序号，写成显式断言（不只靠金标）。
6. **规范守卫**：一条注释级约定 + 单测注释，写明"恒 8K 是 parity-first 的选择，
   改它需要另立计划"——防止下一位接手的人"顺手修正"。
7. **可达性守卫**（P0 实证）：C++ 要引用的每个 mapper 符号必须由**根 crate 可达**
   （`src/rust/src/lib.rs` 的 `pub use fceux11_mapper;`）。删掉这行 ⇒ 符号仍可能进 `.lib`
   但 LTO 会把它连同调用点一起裁掉——`dumpbin` 计数要按"新 crate 的导出数"核对，不只看 probe。
8. **布局守卫**（P1 已有）：`plan_array_length_matches_the_constant`（字面量 16 ↔ `MAX_PLAN_OPS`）、
   `plan_op_layout_is_12_bytes`、`init_struct_is_24_bytes`——C++ 直接读这些结构体，
   布局漂移不能靠金标发现。
9. **WRAM 初值守卫**（r3）：Rust 侧不得"顺手"填 WRAM；单测与注释要写明初值由
   C++ `FCEU_MemoryRand` 决定（§1.2 末、R8）。

---

## 六、风险与 kill criterion

| # | 风险 | 等级 | 控制 |
|---|---|---|---|
| R1 | 存档/状态字节不等价 | 中低 | G-5/G-6 + 旧 `.fcx` 读回一条 |
| R2 | init/power 相位错位 ⇒ 容器状态与 legacy 不一致 | **中**（r4 更正，原判「高」） | §1.4 + `mapper0_phase_test` + M4；**不会丢电池**（`Cart::addSaveGameBuf` 双写） |
| R3 | Rust 持有 WRAM、C++ 注册裸指针 | 中 | 一次分配、地址稳定、close 释放、禁 realloc |
| R4 | 有人按 NES 2.0 "修正"恒 8K | 中 | §1.8 + §五.6；金标即判据 |
| R5 | 新 crate 触发 LTO/链接问题（R14 先例） | **已排除**（P0 实测） | 无依赖叶子 crate 能把 6 个 `#[no_mangle]` 带进 staticlib |
| R6 | 生成头与 `.lib` 不同步（坑 10） | 中 | `dumpbin` 符号计数 + cbindgen 三处接线 |
| R7 | 真实语料薄 | **已闭合**（r6 更新） | P0 统计 ≥30 案；P3/P4 的 A/B 与 golden 测试均含 `nestest`（120 帧）帧级比对 |
| R8 | **WRAM 初值不是恒 0**（r3 新发现） | **已闭合**（r6 更新：原判「高」） | 实现上初值由 C++ `FCEU_MemoryRand` 填（§1.2 末，Rust 只拥有分配）；**覆盖 4 档 `RAMInitOption`** 且变异腿 **M5**（去掉填充）在 option 1/3 实测变红 ⇒ 该类缺陷可被发现 |
| R9 | **合并头丢 `#define`**（r3 新发现） | 中 | P1 用字面量数组长度绕过；根治需另立（§7.5.4） |

**预登记 kill criterion**（触发即停，不在本批硬扛）：

- **K1**：新 crate 在 Release+LTO 链接失败，**且**退到根 crate 模块仍失败。
- **K2**：无法在不改存档布局（tag/长度/顺序）的前提下注册 WRAM。
- **K3**：双载 A/B 不可复现（同一后端两次运行结果不同）。

---

## 七、登记项（本批不做，但不许忘）

### 7.1 UNIF 板级生命周期被顶（**业主裁决：保持等价**）

`src/unif.cpp:74` 硬编码 `create_cart_for_mapper(0)`，`:77-79` 用 forwarder 覆盖
`UNIFCart.Power/Reset/Close`，而板级 Power 刚在 `src/unif_load.cpp:117` 设好
⇒ 任何 UNIF 非 NROM 板的 Power 都会被顶成 **mapper 0 的 Power**。**读码结论，未实测**
（一张 UNIF UNROM 文件即可证）。与 `AGENTS.md` 记的「板级 Reset 仍被 forwarder 顶掉」
同族。**本批把 RustNromCart 放在同一位置，行为与今天逐字等价；修复另立项。**

### 7.2 NES 2.0 下的恒 8K

与 v2.0.5 A5（mapper 4 PRG-RAM）同族。本批不修；若将来要修，须单独立项并同时
处理金标与 NES 2.0 卡带兼容性（A5 的教训：照规范直通会打挂一类真 ROM）。

### 7.3 双存储

`Cart::save_games_` 与 `CartInfo.SaveGame` 并存、只有后者被存档读（§1.4）。
登记，不在本批动。

### 7.4 统计缺口

矩阵里 NROM 用例条数（已在 §1.9 实测回写：≥30 / 79）、75 个未注册 mapper 号（既有，不属本批）。

### 7.5 P0 实测新登记的项（不阻塞本批）

1. **`scripts/do_build.ps1` 用全量 `ctest`，在本机会红**：`bench_tolerance_test`（`perf`
   标签）拿本机墙钟与本机之外的基线比（sd 帧 +9.65%、hq 帧 +28.88%），必红。
   这是 `AGENTS.md` 已记录过的同款性质（跨机不可比），**门禁继续用 `ctest -LE perf`**；
   若要让脚本单独可用，需给 `do_build.ps1` 加 `-SkipPerf` 之类的开关（另立）。
2. **镜像路径漂移（24/79）**：逐个头探测时 23 条 404、1 条 `.fds` 不是 iNES。抽查
   `blargg/apu/apu_mixer.nes` 确认镜像里该目录只有 `apu_mixer_{dmc,noise,square,triangle}.nes`
   —— 是**用例路径与镜像目录结构不一致**，不是网络问题。属矩阵维护项，另立。
3. **`cargo test` 读数陷阱**（§1.10）：不带 `--lib` 时最后一行常是 doctest 的 0 条。
4. **合并头丢掉全部 `#define`（r3 实测，影响 5 个 crate）**：`src/rust/build.rs` 的
   `extract_body()` 为了去掉头文件卫哨，会跳过**任何**以 `#define` 开头的行
   （`build.rs:195-210` 附近），而各 crate 的 cbindgen 头里并没有卫哨、只有真常量。
   实测被丢 **137 个**：debug 43 / formats 65 / media 11 / f11qa 10 / mapper 8。
   今天没炸是因为 C++ 从不引用这些常量；**P1 的 `Plan.ops[MAX_PLAN_OPS]` 差点因此
   产出一个不可编译的头** ⇒ 已改用字面量 `ops[16]` + 单测锁长度。
   根治方案（保留非卫哨 `#define`）会一次性放回 137 个宏、可能与现有 C++ 宏撞名，
   **必须单独立项并全量重编验证**，不在本批做。

---

## 八、变更记录

- **r1（2026-12-06）立项**：业主裁决 mapper 0 全量移植 Rust、过渡期并存、UNIF 保持等价。
  本稿给出事实底座（§1）、目标架构（§2）、P0–P4（§3）、门禁（§4）、守卫（§5）、
  风险与 kill criterion（§6）、登记项（§7）。**未开工，未编译，未实跑。**
- **r2（2026-12-06）P0 完成**：建 Release 构建设基线（`ctest -LE perf` **55/55**；
  Rust 十条门禁 **1197 passed / 22 ignored / 0 failed**）；矩阵语料实测（79 案中
  55 个 iNES 头可读、**30 个 mapper 0**）；新建零依赖叶子 crate
  `crates/fceux11-mapper`（2 条单测）并接通 cbindgen 三处接线；
  **`fceux11_mapper0_probe` 已进 `fceux11_rust.lib` 与生成头 ⇒ K1 不触发**。
  同时登记三条实测副产物：`do_build.ps1` 全量 ctest 会被 `perf` 标签拉红（§7.5.1）、
  镜像路径漂移 24/79（§7.5.2）、`cargo test` 读数陷阱（§7.5.3）。
- **r3（2026-12-06）P1 完成**：`crates/fceux11-mapper` 四个模块（`plan` / `nrom` /
  `state` / `ffi`），**43 条纯单测全绿**；变异腿 **M1 / M2 各自只红对应那一条**、
  还原复绿；六个 ABI 符号进 `.lib`、生成头含四个结构体与六个声明；
  crate 已加入 `.github/workflows/f11qa.yml` 的 Rust 清单（G-3）。
  两处计划修订：`Mapper0Spec` 增加 `mapper_number`（§2.2）、`Plan.ops` 改字面量 16（§7.5.4）。
  两项新发现入册：**WRAM 初值取决于 `RAMInitOption`**（§1.2 末、R8，初始化图案留在 C++）、
  **合并头丢掉 137 个 `#define`**（§7.5.4、R9，根治另立）。
- **r4（2026-12-06）P2 完成**：`src/mapper0_rust.{h,cpp}`（唯一 C ABI 调用点：trampoline +
  计划执行器 + `RustNromCart`）、`SDL.MapperBackend` 开关、两条 bridge 函数、
  `mapper0_phase_test`（14 项断言）。`ctest -LE perf` **56/56**；变异腿 **M4 红后还原复绿**。
  **本轮最重要的事是 M4 逼出的一处更正**：`Cart::addSaveGameBuf` 会双写回
  `CartInfo::SaveGame`（`cart_class.cpp:229-238`）⇒ r1 写的「登记挪到 power ⇒ 电池存档
  永远不写」**不成立**，真实差异只是容器状态与 legacy 不一致 ⇒ **R2 从「高」降为「中」**
  （§1.4 已整节重写）。另记四处实施偏离（D-1…D-4）与一条收紧（env 优先于配置）。
- **r5（2026-12-06）P3 完成**：新增 `mapper0_backend_ab_test`（**64/0**）并跑齐
  `RAMInitOption = 0/1/2/3`；默认后端与 `backend=1` 两遍 `ctest -LE perf` 均 **57/57**；
  变异腿 **M3 红 46/18**、**M5 红 56/8**（失败只在 option 1 与 3 ⇒ R8 闭合）。
  修掉三个**我自己的**测试/工具缺陷：顺序双载 PRNG 状态不对等、进程内首装载/次装载
  不对等、以及 P2 的 `kagami_bridge_mapping_signature`（页指针带偏置、VPage 混用约定
  ⇒ 按芯片分类会把分配地址当成映射差异；**该函数已删除**，改用内容级窗口探针）。
- **r6（2026-12-07）P4 完成，收口**：删掉 legacy C++ mapper 0
  （`NromInitLegacy` / `NromPowerLegacy` / `NromCart` / `nrom_cart.h`）与并存期的后端开关
  （`SDL.MapperBackend` / `FCEUX11_MAPPER_BACKEND` / bridge 的 set-get）。**parity 预言机
  换形态**：从"活着的另一实现"改为**冻结指纹**
  （`tests/fixtures/golden_mapper0_fingerprint.json`，2026-12-06 从 legacy 捕获），
  `mapper0_golden_test` 逐项比对。门禁 **57/57**；变异腿 M3（46/18）、M5（56/8）
  在 golden 测试上复验仍红。`NROM_Init` 符号与 loader 表零改动。
  **r6 补充**：风险表 R7 / R8 的等级据实更正为「已闭合」（P3/P4 已覆盖 4 档 `RAMInitOption`，
estest 帧级比对已做，M5 证明该类缺陷可被发现）。
