# SEC-P0b / S-31 —— 计划执行器的「内存区域长度」缺失

> 批次：2027-01-01 第三方安全审阅的 **P0-b**（worker：S-31）。
> 范围：**只改 `src/mapper_rust_exec.cpp`**（+1 个新测试文件，+1 处既有测试夹具调整，见 §六）。
> 冻结面：**未改** Rust 侧任何文件、**未改** op 编码、**未改** `Env` / `MapperCell`、**未升** ABI rev、**未改** `mapper_rust_bridge.*`。
> 分支：detached HEAD `9eb4a09`（不建分支、不 push）。

---

## 一、缺陷

`src/mapper_rust_exec.cpp` 的 `resolve_mem(env, source, allow_engine)` 只回报**基指针**，
不告诉调用方该区域**有多长**。于是四个「拿缓冲区」的 op 直接拿基指针做偏移 / 把 `size`
交给引擎去拷贝，**既不校验 offset+size 是否落在区域内**：

| op | 缺陷点（修复前的坐标） | 后果 |
|---|---|---|
| `FCEUX11_MAPPER_OP_SETNTAMEM` (10) | `setntamem(base + op.a, ram, page)` | `op.a` 指向区域内的 **1 个 nametable（0x400 字节）**，未校验 `op.a + 0x400 <= 区域长度` ⇒ PPU 从区域外读 1 KiB |
| `FCEUX11_MAPPER_OP_CHEAT_RAM` (13) | `FCEU_CheatAddRAM(pages, op.b, base + offset)` | 未校验 `offset + pages*0x400 <= 区域长度` ⇒ 作弊翻译表指向区域外，作弊写入越界 |
| `FCEUX11_MAPPER_OP_SETUP_PRG_MAPPING` (22) | `SetupCartPRGMapping(op.aux, p, op.b & 0x7FFFFFFFu, ram)` | `size` 可达 **2 GiB**，未校验 `size <= 区域长度` ⇒ 引擎按 size 建映射，越界读 |
| `FCEUX11_MAPPER_OP_SETUP_CHR_MAPPING` (23) | `SetupCartCHRMapping(op.aux, p, op.b & 0x7FFFFFFFu, ram)` | 同上 |

---

## 二、每个区域的字节长度与出处

修复后 `resolve_mem` 回报 `{ptr, len}`。四个来源的长度如下（**全部逐条查证**）：

| source | 含义 | 长度 | 出处（可复核） |
|---|---|---|---|
| `0`（`FCEUX11_MAPPER_MEM_WRAM`） | 该板子的 WRAM 缓冲 | **精确值**（板子把 WRAM 注册成 state cell 时，从 cell 表回查）／否则 `0x8000`（32 KiB）上界 | 精确回查见 §三；上界依据见下 |
| `1..24`（`FCEUX11_MAPPER_MEM_CELL_BASE + k`） | state cell `k` | `env.cells[idx].len` | `MapperCell::len`（Rust `state_cells.rs:46`「Length of the cell in bytes」），C++ 侧 `src/mapper_rust_exec.h:74` |
| `254`（`FCEUX11_MAPPER_MEM_CHR0`） | CHR chip 0 当前缓冲 | `fceu11::g_bus.chr_size()[0]` | 引擎把 chip 的字节数与指针放在一起：`Bus::setup_chr_mapping`（`src/bus.cpp:575`）写 `chr_size_[chip] = size`；每个装载路径都把它设成缓冲区的真实长度：`src/ines_load.cpp:316`（`SetupCartCHRMapping(0, VROM, VROM_size * 0x2000, 0)`）、`src/unif_load.cpp:147`（`SetupCartCHRMapping(0, UNIFchrrama, CHRRAMSize, 1)`）、`src/ines_init.cpp:88` |
| `255`（`FCEUX11_MAPPER_MEM_NTARAM`） | 引擎 NTARAM | `0x800`（2 KiB） | `extern uint8_t (&NTARAM)[0x800]`（`src/ppu_class.h:386`）；Rust 侧同一常量：`plan.rs:596-597`「the PPU's NTARAM (2 KiB)」 |

### WRAM 长度的来龙去脉（唯一一处「无法取到精确值」的地方）

* `Env`（`src/mapper_rust_exec.h:59-94`）是 **rev 6/7 冻结面**，只带 `uint8_t* wram`，**不带长度**；
  真实长度在 `MapperInit::wram_len` → `BridgeState::wram_len`（`src/mapper_rust_bridge.h:49`），
  但 `mapper_rust_bridge.*` 同样冻结 ⇒ **执行器在冻结面内拿不到精确长度**。
* 板子把 WRAM 注册成 state cell 时，**可以从 cell 表精确回查**：h 家族板子的 WRAM 就是
  `StateCells::add` 出来的 cell，且 `wram_ptr()` 返回的就是那个指针
  （例：`src/rust/crates/fceux11-mapper/src/boards/h03.rs:141`
  `let wram = add_cell(&mut cells, b"WRAM\0", WRAM_LEN_EDU2000)?;`，
  `h03.rs:163-165` `wram_ptr()` 返回 `self.wram`）。
  ⇒ 执行器按「cell 指针 == `env.wram`」回查其 `len` ⇒ **h02 SSSNROM 16384 / h03 EDU2000 32768 是精确值**。
* 未注册成 cell 的板子（nrom / latch / addrlatch / mmc3 / f19）走常量上界 `kMapperWramBytes = 0x8000`：
  * nrom / latch / addrlatch：`WRAM_SIZE = 8192`（`boards/nrom.rs:29`、`boards/latch/mod.rs:70`、`boards/addrlatch/mod.rs:52`）；
  * f19：`DUMMY_CHR_LEN = 8192`（`boards/f19.rs:46`，legacy `FCEU_gmalloc_unique(8192)`）；
  * mmc3：`wram_len = wram_kb * 1024`（`boards/mmc3/mod.rs:916`），标准档 8 KiB，1 KiB 档（MMC6/HKROM）更小；
    NES 2.0 的 coolboy 档可到 32 KiB（`64 << n`，`crates/fceux11-formats/src/ines.rs:564`）。
  * 取 32 KiB = **当前任何板子交给执行器的最大 WRAM**，因此**不会误拒任何合法 op**；
    代价是这块区域对「小于 32 KiB 的越界」放行（见 §八遗留 R1）。

---

## 三、越界判定式（全部溢出安全）

记 `L` = 区域长度，`off` = 区域内偏移，`need` = 该 op 实际触碰的字节数。

| op | 该 op 实际触碰的字节 | 判定式（越界 ⇒ 硬错 ⇒ `return false`） | 依据 |
|---|---|---|---|
| 10 `SETNTAMEM` | `base + off` 起的 **1 个 nametable 页 = 0x400** | `off > L \|\| L - off < 0x400` ⇒ 越界 | PPU 从 `vnapage[page]` 读整页（`Bus::setntamem` → `ppu_->set_mirror_page`） |
| 13 `CHEAT_RAM` | `base + off` 起的 **`pages * 0x400`** | `off > L \|\| L - off < pages*0x400` ⇒ 越界 | `FCEU_CheatAddRAM` 注册 `pages` 个槽位，槽位表按 `cpu_addr >> 10` 索引（`src/cheat.cpp:84`）⇒ 1 槽 = 1 KiB；`pages` 槽 ⇒ `pages*0x400` 字节可达 |
| 22 `SETUP_PRG_MAPPING` | `base` 起的 **`size` 字节** | `size > L` ⇒ 越界 | 引擎按 `size` 建 chip 映射并用掩码索引（`src/bus.cpp:545-573`） |
| 23 `SETUP_CHR_MAPPING` | `base` 起的 **`size` 字节** | `size > L` ⇒ 越界 | `src/bus.cpp:575-610` |

* `size = op.b & 0x7FFFFFFFu`（bit31 是 ram 标志）⇒ 最大 2 GiB。
* 全部写成 `off > L || L - off < need` 形式 ⇒ **没有 `off + need` 的加法溢出**。
* 越界一律 `FCEU_PrintError(...)` + `return false`（沿用本文件既有错误风格：**未知即硬错，绝不 clamp、绝不截断**）。
  `apply_plan` 收到 false ⇒ `last_plan_errors++` + `set_init_failed()` ⇒ 装载器判失败（`src/ines_init.cpp` / `src/unif_load.cpp`）。

---

## 四、改动行

### `src/mapper_rust_exec.cpp`（+141 / −11）

| 行 | 内容 |
|---|---|
| 404-435 | S-31 说明块：四个来源的长度与出处 |
| 443 | `constexpr uint32_t kMapperWramBytes = 0x8000u;`（WRAM 上界，见 §二） |
| 446 | `constexpr uint32_t kMapperNtaramBytes = 0x800u;` |
| 449 | `constexpr uint32_t kMapperNametableBytes = 0x400u;` |
| 455 | `constexpr uint32_t kMapperCheatSlotBytes = 0x400u;` |
| 457-471 | `wram_region_bytes(env)`：按 cell 指针回查 WRAM 的精确长度，否则用上界 |
| 482-515 | `resolve_mem(env, source, allow_engine, uint32_t* out_len)`：新增出参，四个来源各自回报长度 |
| 592-611 | op 10：`region_len` + `off > L \|\| L - off < 0x400` 判定 |
| 650-670 | op 13：`region_len` + `off > L \|\| L - off < pages*0x400` 判定 |
| 728-746 | op 22：`region_len` + `size > L` 判定 |
| 756-774 | op 23：`region_len` + `size > L` 判定 |

**未改动**：`Env` / `MapperCell` / op 编码 / ABI rev / `mapper_rust_bridge.*` / Rust 侧任何文件。

---

## 五、回归测试

新建 `tests/f11qa/boards/security_p0_s31_test.cpp`（**本次提交不含 `tests/CMakeLists.txt`**，
注册由集成者统一做；本次构建验证用的是临时注册，提交前已还原，见 §七）。

测试用的区域刻意做小，让「越界」写得出来：

| source | 长度 |
|---|---|
| 0 WRAM | 8192 |
| 1 cell 0 | 1024 |
| 2 cell 1 | 4096 |
| 254 CHR0 | 8192（测试自己 `SetupCartCHRMapping(0, g_chr0, 8192, 0)` 装上） |
| 255 NTARAM | 2048（引擎自带） |

腿（每条都断言 **plan 走失败路径** 或 **仍然成功**）：

* **op 10**：cell0 偏移 `0x000`（正好塞下）**成功**；`0x400`（多一字节）**失败**；
  cell1 偏移 `0xC00`（正好塞下）**成功**、`0xC01` **失败**；
  NTARAM 偏移 `0x400`（正好塞下）**成功**、`0x401` **失败**；
  CHR0 偏移 `0x1C00`（正好塞下）**成功**、`0x1C01` **失败**。
* **op 13**：cell0 `pages=1`（正好塞下）**成功**、`pages=2` **失败**；
  cell0 `pages=1, offset=0x100`（越界）**失败**；
  cell1 `pages=4`（正好塞下）**成功**、`pages=4, offset=1` **失败**；
  WRAM `pages=8`（各 Rust 板子的旧编码）**成功**。
* **op 22**：cell0 `size=1024`（正好塞下）**成功**、`size=2048` **失败**、`size=0x7FFFFFFF`（2 GiB 攻击）**失败**；
  cell1 `size=4096` **成功**；WRAM `size=8192` **成功**。
* **op 23**：cell0 `size=1024` **成功**、`size=2048` **失败**；cell1 `size=4096` **成功**、`size=4097` **失败**；
  WRAM `size=8192` **成功**。
* **失败路径确实是失败路径**：被拒的 op 22 之后 `g_bus.prg_ptr()[0x11] == nullptr`、
  `prg_size()[0x11] == 0` ⇒ 引擎**从未**拿到那个坏指针（不是「碰巧没崩」）。

---

## 六、既有测试夹具的一处必要调整（超出声明的单文件范围，请复核）

`tests/f11qa/boards/mapper_op_p1_4_test.cpp`（P1-4 的 op 契约锁）**断言了 S-31 要修的那个行为**：

| 既有断言 | 原夹具 | 修复后为何必须改 |
|---|---|---|
| `kind 22 is applied, not refused`：`SetupPrgMapping(chip, mem_cell(1), 32768)` | `g_cell1[4096]` | 32 KiB 的 chip 映射到 **4 KiB** 的 cell ⇒ 越界 ⇒ 必须被拒 |
| `kind 23 is applied, not refused`：`SetupChrMapping(chip, mem_cell(0), 4096)` | `g_cell0[1024]` | 4 KiB 的 chip 映射到 **1 KiB** 的 cell ⇒ 越界 ⇒ 必须被拒 |
| `kind 13 accepts a state cell source with an offset`：`CheatRam(mem_cell(0), pages=1, offset=0x100)` | `g_cell0[1024]` | 可达区间 `0x100..0x4FF` 超出 1024 字节的 cell **256 字节** ⇒ 越界 ⇒ 必须被拒 |

**改法**：把两个测试 cell 放大到「这些 op 恰好合法」的最小尺寸 ——
`g_cell0[1024] → g_cell0[4096]`、`g_cell1[4096] → g_cell1[32768]`
（`MapperCell` 初始化用的是 `sizeof(...)`，随之自动跟随）。

另外还有**第 4 处**同性质断言：同一测试末尾「bridge wiring」那条腿

```cpp
apply_one(raw_op(FCEUX11_MAPPER_OP_SETUP_PRG_MAPPING, 0x10,
                 1 /*mem_cell(0)*/, 0x2000u), benv);
```

它用的是**活的 MMC3 上下文**的 cell 0，而 MMC3 的 cell 0 是 `KTEX`（1 字节，
`boards/mmc3/mod.rs:627`）⇒ 8 KiB 的 chip 映射到 1 字节的 cell ⇒ 越界。
**改法**：size 取该 cell 自己的长度（`init.cells[0].len`）—— 这条腿的意图是
「证明 bridge 把 cell 表转发进了执行器」，与具体 size 无关。

**该测试的每一条断言含义不变**，只是夹具不再越界；「越界必须被拒」由新测试
`security_p0_s31_test` 承担（该测试的 26 条腿里有 12 条正是越界腿）。

> ⚠️ 这是本次提交里**唯一**超出「只改 `src/mapper_rust_exec.cpp` + 新增测试文件」声明范围的改动。
> 不改它 ⇒ `mapper_op_p1_4_test` 必红 ⇒ ctest 不可能 109/109。改动本身是机械的、可复核的。

---

## 七、门禁读数

工作区：`D:\Documents\GitHub\FCEUX11\build\wt-sec-s31`（detached HEAD `9eb4a09`），
构建目录 `build-agent`（Ninja / Release / MSVC 19.x，`-j 2`），
`CARGO_TARGET_DIR = build-agent\cargo`。

| 门禁 | 读数 |
|---|---|
| `cmake -S . -B build-agent -G Ninja -DCMAKE_BUILD_TYPE=Release` | **EXIT=0**（「Using local vcpkg_installed」） |
| `cmake --build build-agent -j 2` | **EXIT=0**（1451/1451，含 Rust crate `direct-adapter` 与全部 LTCG 链接） |
| `ctest --test-dir build-agent -LE perf` | **110/110 全绿**（基线 109 + 本次临时注册的 `security_p0_s31_test`；耗时 125.9 s） |
| `cargo test -p fceux11-mapper --lib` | **706 passed / 0 failed** |
| `cargo test -p fceux11-formats --lib` | **171 passed / 0 failed** |
| `cargo test -p f11qa` | **185 passed / 0 failed**（lib）+ 其余集成套件全绿 |
| `python scripts/license_headers/check.py` | **OK**：scanned 714 / whitelist 58 / 每个文件都带 GPL 文本或已白名单 |
| `python scripts/mapper_audit/gen_unif_board_codes.py --check` | **OK**：checked 158 names / rust-covered 125 / **mismatches 0** |
| `python scripts/mapper_audit/mapper_legacy_audit.py --self-test` | **自检全部通过**（init_total 341=341 / init_rust 253=253 / init_legacy 88=88 / legacy_lines 12646=12646 …） |

12 个已迁族 + 4 个族级锚门禁（`mapper_b3a/b3b/b3c/b3d_anchor_test`）+
4 个 P0 安全测试（`security_p0_a/b/c/d_test`）**全绿**；
`mapper_op_p1_4_test` 亦全绿（夹具调整后，见 §六）。

---

## 七之二、变异清单（注入 → 红 → 按字节还原 → 绿）

变异工具：`build-agent/_tools/mutate.py`（`backup` / `m1` / `m2` / `restore`），
每轮只重建 `fceux11_security_p0_s31_test` + `fceux11_mapper_op_p1_4_test` 两个目标。

| 变异 | 注入点 | 红点 | 还原 | 还原后 |
|---|---|---|---|---|
| **M1** 去掉某个 op 的长度校验 | `src/mapper_rust_exec.cpp` op 22（`SETUP_PRG_MAPPING`）：**整段** `if (size > region_len) { …; return false; }` 被删除 | `security_p0_s31_test` **红**（Passed 23 / Failed 3）：<br>· `op 22 refuses a chip size that runs past the region`<br>· `op 22 refuses a 2 GiB chip size over a 1 KiB region`<br>· `a refused op 22 leaves the chip unmapped`<br>`mapper_op_p1_4_test` **仍绿** ⇒ 判别力来自新测试 | `mutate.py restore`（从字节级备份还原） | **绿**（2/2 通过） |
| **M2** 把「硬错」改成 clamp/截断 | `src/mapper_rust_exec.cpp` op 10（`SETNTAMEM`）：越界时不再 `return false`，改为把偏移 **clamp** 成 `region_len - 0x400` 后继续执行 | `security_p0_s31_test` **红**（Passed 22 / Failed 4）：<br>· `op 10 refuses a nametable page that runs past the region`<br>· `op 10 refuses one byte past the last in-range page of a cell`<br>· `op 10 refuses one byte past the end of NTARAM`<br>· `op 10 refuses one byte past the end of CHR chip 0`<br>`mapper_op_p1_4_test` **仍绿** | `mutate.py restore` | **绿**（2/2 通过） |

**按字节还原的自证**：还原后 `src/mapper_rust_exec.cpp` 的 SHA256 =
`ED11A93CED659A387ED0C8C9D09E2354CE4E9BD8DD8C23092DD0A3577BFF412E`，
与变异前的备份**逐字节相同**（`identical=True`）。
提交前 `MUTATION-` / `nt_off` 残留扫描：**0 命中**。

---

## 八、遗留问题 / 需要业主裁决

* **R1（唯一未取到精确值的地方）**：`Env` 不带 WRAM 长度，而 `Env` 与 `mapper_rust_bridge.*` 都是冻结面。
  现做法：板子把 WRAM 注册成 state cell 时**精确回查**（h02/h03 等），
  否则用 32 KiB 上界（`kMapperWramBytes`）。
  ⇒ **后果**：对「WRAM 实际 8 KiB、但请求落在 8..32 KiB 之间」的越界**放行**。
  **要彻底闭合需要给 `Env` 加一个 `wram_len` 字段（冻结面改动）或让 `resolve_mem` 走 `BridgeState`**
  ⇒ **属于冻结面，超出本 worker 权限，停下报告，请业主裁决**。
  （注：S-31 的主攻击面 —— 22/23 的 `size` 最多 2 GiB —— 在 WRAM 上**已被这条上界挡住**。）
* **R2**：MMC3 的 NES 2.0 coolboy 档若声明 **> 32 KiB** 的 WRAM（`64 << n`，n ≥ 10），
  其 `CheatRam` 的可达区间会超过 32 KiB 上界 ⇒ 会被**误拒**（fail-closed，但确实是行为变化）。
  当前测试语料未见此类板子。
* **R3**：`wram_region_bytes()` 靠「cell 指针 == `env.wram`」回查。
  这是**指针相等**而非显式声明；若将来某板子把 WRAM 做成某个 cell 的**子区间**，
  回查会落空 ⇒ 退回 32 KiB 上界（宽松方向，安全）。