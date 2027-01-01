# E 线审计报告 —— FCEUX11 GBA 核心 + Rust Lua 引擎 + 测试基础设施

> 审计对象：`D:\Desktop\FCEUX11-main`（快照与公开上游 Laffinty/FCEUX11 commit `2e24cb15c77b` 一致）
> 审计线：GBA 硬件核心（`src/rust/crates/gba-core/**` + `src/rust/src/gba/**`）、Rust Lua 引擎（`src/rust/crates/fceux11-lua/**` + `src/lua-engine.cpp` + `src/auxlib.lua`）、GBA C++ 桥（`src/gba_load.cpp`）、测试基础设施（`src/rust/crates/f11qa/**` + `tests/f11qa/**`）
> 方法：**纯静态分析**（只读 `read` / `grep` / `glob` 与只读 PowerShell）。**未编译、未运行任何仓库内程序/脚本/测试、未修改任何产品文件。** 仅写入本报告文件。
> 攻击模型：不可信 `.gba` ROM 字节完全可控；不可信 GBA 存档（`.fm2`/GBA state）字节可控；Lua 脚本为**用户主动加载**的可信功能（但需评估越权能力与内存安全）；测试基础设施的使用者为仓库维护者。
> 交叉引用：C++ 核心解析属 cpp-core 线；Qt 驱动属 qt-drivers 线；Rust 其余 crate 属 rust-ffi 线；构建/供应链属 supplychain 线。本报告只在边界处引用。

---

## 1) 范围与方法

### 1.1 覆盖范围（逐模块清单见 §5）

| # | 模块 | 路径 | 关键关注点 |
|---|---|---|---|
| M1 | GBA CPU (ARM) | `src/rust/crates/gba-core/src/cpu/arm/**` | 地址计算、位移、桶形移位、乘法/除法边界、块传输 LDM/STM、写回语义 |
| M2 | GBA CPU (Thumb) | `src/rust/crates/gba-core/src/cpu/thumb/**` | 半字/字读写奇偶对齐、寄存器偏移寻址、符号扩展 |
| M3 | GBA LCD | `src/rust/crates/gba-core/src/cpu/hardware/lcd/**` | 调色板/VRAM/OAM 索引越界、仿射矩阵、图层扫描 |
| M4 | GBA 总线 | `src/rust/crates/gba-core/src/bus.rs` | 地址译码、未映射区、宽度对齐、panic 边界 |
| M5 | GBA 内部内存 | `src/rust/crates/gba-core/src/cpu/hardware/internal_memory.rs` | ROM/BIOS/EWRAM/IWRAM/SRAM/Flash/EEPROM/GPIO/RTC 索引 |
| M6 | GBA SWI 层 | `src/rust/src/gba/swi/**` | LZ77/Huffman/RLE 解压、BitUnPack、affine、unfilter、寄存器 RAM reset |
| M7 | GBA 存档/状态 | `src/rust/src/gba/save.rs` | serde 反序列化长度/索引、指纹校验、栈需求 |
| M8 | GBA FFI | `src/rust/src/gba/frame.rs`, `ffi.rs` | 指针/长度校验、`gba_load_rom`、`gba_savestate_*`、`gba_battery_*` |
| M9 | GBA 其他 | `src/rust/src/gba/{audio,rtc,overlay,waitprobe,cartprobe,gate,bios,decoupling}.rs` | 音频环、RTC、探针、白名单守卫有效性 |
| M10 | GBA C++ 桥 | `src/gba_load.cpp` | FFI 接线、缓冲区大小、错误处理 |
| M11 | Rust Lua 引擎 | `src/rust/crates/fceux11-lua/**` | 标准库集合、沙箱、脚本加载路径、mem hook 地址校验、栈平衡、GC/生命周期、`AtomicPtr` 线程安全 |
| M12 | Lua C++ 壳 | `src/lua-engine.cpp`, `src/drivers/Qt/LuaControl.cpp`, `src/fceu.cpp`, `src/drivers/Qt/fceuWrapper.cpp` | 脚本自动加载路径、hook 区域计算、线程拓扑 |
| M13 | 测试基础设施 | `src/rust/crates/f11qa/**`, `tests/f11qa/**` | `freopen` 重定向、子进程命令行拼装、`std::system`/`_popen` 调用点 |

### 1.2 方法

1. 对每个**外部可控字节入口**（ROM、存档、state、battery、脚本）反推调用链，判定「可达性前提」；不可达者标「不适用」而非「已核查未发现」。
2. 对每个**长度/索引字段**核对：分配大小与写入长度是否同源、是否有符号/截断、比较是否用无符号、越界是否有 `panic!` 兜底。
3. 对 Lua 引擎，**直接读取 cargo registry 中的 mlua 0.10.5 / mlua-sys 0.6.8 / lua-src 547.0.0（Lua 5.1.5）源码**，确认 `Lua::new()` 实际加载的标准库集合与 mlua 的沙箱边界（`StdLib::ALL_SAFE`、`disable_c_modules`、`luaL_loadbufferx` 的 mode 检查），不凭记忆下结论。
4. 对「后门/隐藏通道」专项：在 GBA 与 Lua 两个 crate 内穷举 `TcpStream/UdpSocket/reqwest/Command::new/std::process`，并检查 panic hook / 诊断日志的写入目标。

### 1.3 关键前提（贯穿全文）

- **GBA ROM 与 GBA 存档是不可信输入**：`.gba` 文件与 GBA savestate 文件可由第三方提供，字节完全可控。本报告的所有 GBA 侧发现按此前提评级。
- **Lua 脚本是用户主动加载的可信功能**：用户在 LuaControl 对话框或「打开文件」对话框中显式选择 `.lua`。因此「脚本拥有完整文件系统/进程权限」本身**不是**漏洞，但**自动加载路径**与**沙箱缺失的越权面**仍需评估。
- **测试基础设施的使用者是仓库维护者**：`tests/f11qa/**` 里的 `std::system` 调用由构建系统触发，其输入路径来自仓库内固定 fixture 或 `argv[0]`，不来自 ROM/存档等不可信输入。

---

## 2) 发现表

| ID | 标题 | 级别 | 置信度 | file:line | 前提 | 影响 | 修复 |
|---|---|---|---|---|---|---|---|
| E-01 | Lua 引擎以 `Lua::new()` 创建状态，**加载 `io` / `os` / `package` 全套标准库**，Lua 脚本因此拥有任意文件读写、`os.execute` 任意命令执行、`dofile`/`loadfile`/`loadstring` 任意 Lua 代码加载能力；引擎未做任何沙箱化 | **Medium**（沙箱缺失，能力评估项） | 高 | `src/rust/crates/fceux11-lua/src/lib.rs:289`；mlua 侧 `mlua-0.10.5/src/state.rs:187-192` + `stdlib.rs:79`；Lua 侧 `lua-src-547.0.0/lua-5.1.5/linit.c:18-25`、`lbaselib.c:450,455,457`、`loslib.c:38,224` | 用户加载一个**来路不明**的 `.lua`（例如从第三方「作弊脚本」站点下载、或被放进 `luaScripts/` 目录、或经 §2.2 的自动加载路径触发） | 该脚本可：`os.execute` 在用户权限下执行任意命令；`io.open` 读写/删除/覆盖任意本地文件（含 `FCEUX11` 自身的配置与存档）；`require`/`dofile` 拉取并执行其他 Lua；`os.getenv` 读环境变量。后果等价于「用户运行了一个可执行文件」 | 改用 `Lua::new_with(StdLib::ALL_SAFE & !(StdLib::IO \| StdLib::OS \| StdLib::PACKAGE), LuaOptions::default())`，并按需只开 `TABLE/STRING/MATH`；如确需文件访问，改为经由一个**显式的、白名单化的**宿主接口（如 `emu.readfile(path)` 只读、限定基目录前缀），而不是把 `io`/`os` 整包交给脚本；至少在 UI 上明确提示「Lua 脚本可执行任意命令」 |
| E-02 | Lua 引擎的**自动加载路径**存在：配置项 `SDL.LuaScript` 在每次启动时被读取并**自动执行**其中的 `.lua` 路径 | Medium | 高 | `src/drivers/Qt/fceuWrapper.cpp:1145-1162`（`g_config->getOption("SDL.LuaScript", &s)` → `FCEU_LoadLuaCode(s.c_str())`）；选项注册 `src/drivers/Qt/config.cpp:758` | 攻击者能写入 FCEUX11 的配置文件（配置目录可写、或配置随「便携版」分发、或用户从不可信来源取得一份配置） | 配置文件中的一行路径即可在**每次启动时**执行任意 Lua；结合 E-01 即为「持久化任意命令执行」。这是 E-01 从「用户主动加载」升级为「无需交互」的**关键放大器** | 删除自动加载路径，或至少：改为**每次启动需用户确认**、路径必须解析到基目录/受控 `luaScripts/` 目录内（拒绝绝对路径与 `..`）、并清除配置里的持久化值（当前已在读取后立即 `setOption("SDL.LuaScript", "")` 置空，但该置空发生在**读取之后**，且下一进程仍会从磁盘读到原始值——见修复说明） |
| E-03 | `src/drivers/Qt/config.cpp:758` 注册 `SDL.LuaScript` 时使用了**另一个键名** `"loadlua"`（`config->addOption("loadlua", "SDL.LuaScript", "")`），与消费端 `getOption("SDL.LuaScript", …)` 的键不一致；两处键名的一致性未在任何地方被断言 | Low（待验证） | 中 | `src/drivers/Qt/config.cpp:758` vs `src/drivers/Qt/fceuWrapper.cpp:1147` | 需要确认 `addOption` 的两参语义（哪个是磁盘键、哪个是内存键） | 若两参分别是「磁盘名/内存名」，则行为正确、E-02 成立且**磁盘上**的键是 `loadlua`；若不是，则磁盘上根本没有 `SDL.LuaScript` 这一键，则 E-02 的「攻击者写入配置即可自动执行」的**可达性前提不成立**（该路径成为死代码） | **待验证**：读 `config->addOption` 的定义确认参数语义。若磁盘键为 `loadlua`，本条降级为「信息项」并把 E-02 的前提改写为「攻击者能写配置文件中的 `loadlua` 键」；无论哪种结论，都应补一条断言把两处键名绑在一起 |
| E-04 | Lua `memory.readbyterange(addr, len)` 的 `len` 是 Lua 传入的 `i64`，**无上界**：`Vec::with_capacity(len as usize)` 可被要求分配任意大的缓冲 | Low | 高 | `src/rust/crates/fceux11-lua/src/bindings/memory.rs:64-74`（`len<0` 只挡负数，正数无上界） | 恶意/失控的 Lua 脚本调用 `memory.readbyterange(0, 2^40)` | 巨量内存分配 → 宿主内存耗尽或 `abort`（release profile `panic="abort"`，见 `src/rust/Cargo.toml` profile.release）→ 模拟器崩溃（DoS）。脚本本身已是可信功能，故评级 Low；但它把「脚本 bug」放大成「宿主崩溃」 | 给 `len` 设上限（如 64 KiB，超出报错返回 nil）；`with_capacity` 改为 `Vec::new()` + `reserve` 后仍受同一上限约束；或用 `try_reserve` 并把失败转成 Lua 错误 |
| E-05 | GBA 总线把**未映射地址的写入**记入一个**无界 `HashMap<usize,u8>`**（`unused_region`），恶意 ROM 可用它做无界内存增长 | Low | 高 | `src/rust/crates/gba-core/src/bus.rs:1203-1206`（`self.unused_region.insert(address, value)`），写入路径 `write_raw`；读取路径 `bus.rs:1138-1141`；同型插入另见 `bus.rs:258,279,394,398,518,594,853,1067` | 恶意 ROM 用 `STR`/DMA 向 `0x0400_00E0-0x0400_00FF`、`0x0400_004E-0x0400_005F` 或 `0x0004_0000-0x1FFF_FFFF` 大量写入不同地址 | 每个不同地址插入一个 HashMap 条目；ROM 可在 `0x0004_0000..=0x01FF_FFFF` 这段**未映射但被 `write_raw` 覆盖**的区间里写入百万级不同地址 → HashMap 膨胀到数百 MB → 内存耗尽（DoS）。写入路径同时把 `0x1000_0000..=0xFFFF_FFFF` 全段纳入 | 给 `unused_region` 加容量上限（例如 64 Ki 条目）并在超限时丢弃写入（`debug` 级日志即可）；或对完全未映射的区间直接丢弃而不记录（保持只读 0 语义） |
| E-06 | GBA `SWI 0x0B/0x0C`（`CpuSet` / `CpuFastSet`）的**计数与目的地址完全来自寄存器**，无上界与范围校验；写循环的地址可绕回并落到模拟器内存的任何位置 | Low | 高 | `src/rust/crates/gba-core/src/cpu/arm7tdmi.rs:1347-1420`（`count = control & 0x1FFFFF`；`dest` / `src` 取自 r0/r1） | 恶意 ROM 执行 `SWI 0x0C`，r2 的计数取 `0x1FFFFF`（2097151），r1 指向 `0x0200_0000` 附近 | 单条指令即写入/读取最多约 8 MiB 模拟器内存；写越界不会越出**宿主**内存（总线把地址掩到 32 位，见 `bus.rs:1152-1154`），故**不是**宿主内存破坏；但结合 E-05 可让 `unused_region` 在一条指令内长到百万条 → 内存耗尽（DoS）。这与真实硬件行为一致（BIOS 也不做范围检查），故是**保真度 vs 健壮性**的取舍 | 若要保真：保持行为，但在 `gba_step_frame` 的每帧预算之外加「单条指令写入字节数」上限（例如 >1 MiB 即中止该 SWI 并让 `SWI` 返回）；若要保真度优先：在报告/文档中明确登记「恶意 ROM 可致内存耗尽」为已知限制 |
| E-07 | GBA 状态（savestate）反序列化把 `working_ram` / `working_iram` / `sram` 作为**任意长度的 `Vec<u8>`** 从 JSON 读入，随后被总线**按固定下标直接索引**；长度与下游下标范围无一致性校验 | **Medium** | 中高 | 长度不受控：`src/rust/crates/gba-core/src/cpu/hardware/internal_memory.rs:147,150,166`（`working_ram`/`working_iram`/`sram` 均无 serde 长度约束）；索引点：`internal_memory.rs:689-691`（`working_ram[get_unmasked_address(…) - 0x0200_0000]`）、`:694`（`working_iram[unmasked - 0x0300_0000]`）、`:706`（`sram[offset & (sram.len() - 1)]`）、写侧 `:739,743,746,751,795-796` | 攻击者提供一份**合法 GBA 存档**（`gba_savestate_load` 的调用点 `src/gba_load.cpp:320-342`，用户从对话框加载 `.fm2`/GBA state 文件），其 JSON payload 把 `working_ram` 改成一个**短数组**（例如 10 字节） | 加载**本身**成功（`apply_state` 只校验 ROM 指纹，不校验内存长度），随后任何一次对 `0x0200_0000` 段的读写即 `Vec` 下标越界 → **panic**；release profile 为 `panic = "abort"`（`src/rust/Cargo.toml`）→ **整个模拟器进程终止**（DoS）。另：`sram.len() - 1` 在 `sram.len() == 0` 时下溢（`internal_memory.rs:795-796` 与 `:706`） | 在 `apply_state`（`src/rust/src/gba/frame.rs:596-653`）里，替换内核之后**重新构造**三个缓冲为固定长度（`working_ram` = 0x40000、`working_iram` = 0x8000、`sram` = `backup_type.buffer_size()`），只从解码结果**拷贝** `min(len, expected)` 字节；或把这三个字段改为 `Box<[u8; N]>` 固定数组（与 `lcd/memory.rs:91,103,114,124` 已有的 `serde_as` 固定长度做法一致），使长度不符直接解码失败 |
| E-08 | GBA `CartridgeHeader::new` 对短于 `0xE0` 的数据**直接 panic**（`.expect("extracting …")`），而 `MIN_CARTRIDGE` 只要求 0x200 字节 ⇒ 该 panic 不可达 | Low（不适用） | 高 | `src/rust/crates/gba-core/src/cartridge_header.rs:136-178,234-298`（`expect`）；长度闸门 `src/rust/src/gba/frame.rs:74,269`（`MIN_CARTRIDGE = 0x200`）；调用点 `src/rust/crates/gba-core/src/gba.rs:82` | 需要长度 < 0xE0 的 ROM | **不适用**：最短路径 `gba_load_rom` 先过 `MIN_CARTRIDGE`（0x200 > 0xE0）才建机，`CartridgeHeader::new` 拿到的 ROM 一定 ≥ 0x200 字节 ⇒ `expect` 不可达 | 无需修复；若日后放宽 `MIN_CARTRIDGE`，须同步改为返回 `Option`/`Result` |
| E-09 | GBA `unused_region` / `internal_memory` 的 `unimplemented!()` / `panic!()` 边界在**总线译码层**不可达（译码表先覆盖了全部 32 位地址空间） | Low（不适用） | 中高 | `src/rust/crates/gba-core/src/cpu/hardware/internal_memory.rs:728`（`unimplemented!`）、`:443`（`unreachable!("address is outside the Game Pak ROM windows")`）；总线译码 `src/rust/crates/gba-core/src/bus.rs:1080-1146`（读）、`:1152-1212`（写） | 需要一个总线会路由过去、但译码表未覆盖的地址 | **不适用**：`bus.rs` 的 `read_raw`/`write_raw` 对 `0x0000_0000..=0xFFFF_FFFF` 每一段都有落点（BIOS/ROM/IO/调色板/VRAM/OAM/未映射），`internal_memory::read_at` 只被译码表的三个窗口（`0x0000-0x3FFF`、`0x0200-0x03FF_FFFF`、`0x0800-0x0FFF_FFFF`）调用，其 `unimplemented!` 分支在这三个窗口内确实不可达 | 无需修复；但建议把 `unimplemented!` 换成「返回 0 + debug 日志」，以免将来新增译码窗口时把一个 panic 引进热路径 |
| E-10 | GBA `SWI 0x10`（BitUnPack）的 `source_len` 来自总线读出的半字（攻击者可控），据此 `vec![0u8; source_len]` 分配；`required_words` 由此推得的输出字数亦无独立上限 | Low | 中 | `src/rust/src/gba/swi/mod.rs:439`（`source_len: cpu.read_half_word(desc, false)`）、`:476`（`let mut source = vec![0u8; usize::from(info.source_len)]`）、`:481`（`vec![0u32; bitunpack::required_words(info)]`） | 恶意 ROM 调用 `SWI 0x10`，描述符里的 `source_len` 取 0xFFFF | 最大 64 KiB 分配 + 相应输出缓冲；输出长度受 `dest_width`/源长度共同约束，写入落在**模拟器**内存（总线掩 32 位），**不是**宿主内存破坏。相对 B-06 类「巨量分配」为小两个数量级，故 Low | 给 `source_len` 与输出字数设一个显式上限（例如各 1 MiB）；超限时返回 `BadSourceWidth` 同类的错误而非继续 |
| E-11 | `tests/f11qa/**` 中 14 处 `std::system(cmd)` / `_popen(cmd)` 构造的命令行含**未转义的路径**（`quote_arg` 只做「加双引号」，不转义内部引号与 `%`/`&`/`^` 等 cmd 元字符） | Low（不适用） | 中 | 构造点 `tests/f11qa/boards/mapper_f01_test.cpp:87-89,166-169`（`quote_arg` 仅 `"` + s + `"`）；同型：`mapper_f01_test.cpp:169`、`mapper_f05_test.cpp:368`、`mapper_f15_test.cpp:337`、`mapper_b3a_anchor_test.cpp:220`、`mapper_b3b_anchor_test.cpp:228`、`mapper_b3c_anchor_test.cpp:227`、`mapper_b3d_anchor_test.cpp:226`、`mapper_p3a_anchor_test.cpp:223`、`mapper_p3b_anchor_test.cpp:181`、`mapper_p3c_anchor_test.cpp:442`、`mapper_p3c_migration_test.cpp:335,518`、`mapper_p3d_anchor_test.cpp:215`、`mapper_p3_pilot_test.cpp:193`、`tests/f11qa/crash_once_test.cpp:203-209` | 需要能把引号/元字符注入到**构建目录路径**或**临时文件名**的一方 | **不适用（对不可信文件输入）**：命令中的变量是 (a) `std::filesystem::absolute(argv[0])`（自身可执行文件路径）、(b) 编译期固定的临时文件名（`"f01_probe_tmp_" + sc.name + ".txt"`，`sc.name` 是源码里的字面量）、(c) `GetModuleFileNameA` 得到的自身路径。三者都不来自 ROM/存档/Lua 等不可信输入 ⇒ **不存在命令注入路径**。残留风险仅是「构建目录路径含引号」这种自伤场景 | 让 `quote_arg` 做真正的 cmd 转义（内部 `"` → `\"`，并拒绝含 `"` 的路径；或改用 `CreateProcess` + 参数数组，彻底不经 cmd 解析） |
| E-12 | `src/rust/crates/f11qa/src/runner/lua.rs` 的 `freopen` 捕获把 stdout/stderr 重定向到 `std::env::temp_dir()` 下**由脚本名拼出的**文件名 | Low（不适用） | 中 | `src/rust/crates/f11qa/src/runner/lua.rs:246-249`（`unique = format!("kagami_lua_{}_{}", std::process::id(), script_name)`，仅取 basename，见 `:185-188`）、`:135-152`（`capture_stream` → `freopen`） | 需要能把 `script_name` 造成含路径分隔符或 `..` 的值的一方 | **不适用**：`script_name` 经 `script_base_name` 只保留最后一个 `/`/`\` 之后的片段 ⇒ 不含分隔符；且文件名以 PID 开头写入系统临时目录 ⇒ 只是一个**可预测的临时文件**（同 PID 下可被同用户进程抢写/读），不是路径穿越 | 若要收紧：改用 `std::env::temp_dir().join(format!("f11qa_lua_{}.out", std::process::id()))`（去掉脚本名），或用 `create_new` 语义避免覆盖 |
| E-13 | `src/rust/crates/f11qa/src/adapter/subprocess.rs` 的子进程**命令行拼装**完全来自 manifest 的 `input.binary` / `input.args` | Info（不适用） | 高 | `src/rust/crates/f11qa/src/adapter/subprocess.rs:80-100`（`binary` → `bin_path`）、`:135-141`（`Command::new(&bin_path).args(&test.input.args)`）；字段定义 `src/rust/crates/f11qa/src/manifest/schema.rs:97,100` | 需要能改写 `tests.json` 的一方 | **不适用**：用的是 `std::process::Command` 的**参数数组**，**不经 shell**，因此不存在命令注入；`binary` 只允许仓库内构建产物或裸名（回退到 `bin_dir`/`PATH`）。`working_dir` 同样来自 manifest，但只是 `current_dir` | 无需修复 |
| E-14 | Lua 引擎的 `AtomicPtr<LuaEngine>` 全局指针：`get_engine()` 从共享原子读出 `*mut LuaEngine` 并产出 `&mut`，其**类型系统不保证**同一时刻只有一个 `&mut` 存活（源码注释自陈「已知理论上的不健全」） | Low（文档与实现不一致） | 中高 | `src/rust/crates/fceux11-lua/src/lib.rs:65`（`static LUA_ENGINE_PTR: AtomicPtr<c_void>`）、`:76-79`（`get_engine` → `raw.as_mut()`）、`:53-64`（自陈的「Known theoretical unsoundness」） | 需要 GUI 线程与模拟线程**同时**进入任一 `fceux11_lua_*` | **当前不可达**（结论见 §3.6）：所有 `fceux11_lua_*` 调用点都在同一个 `FCEU_WRAPPER_LOCK` 互斥量之内（模拟线程在 `fceuWrapper.cpp` 的帧循环内、GUI 线程在 `LuaControl.cpp:429/443` 与 `ConsoleWindow.cpp:579` 内），故互斥。但**源码注释声称的约束与实际调用拓扑不一致**（注释说「GUI 线程只调用 init/shutdown」，实际 GUI 线程还调用 `load_script`/`stop`），一旦将来有人在锁外调用，Rust 侧**没有任何**防护 | 把「约束」从注释变成**类型**：把 `LUA_ENGINE_PTR` 换成 `Mutex<Option<Box<LuaEngine>>>`，或在 `get_engine()` 上加一个运行时断言（例如记录 owner thread id，不匹配即拒绝）。同时**修正文档注释**使其与实际调用点一致 |

---

## 3) 每条发现的证据链与可达性

### 3.1 E-01 —— Lua 引擎无沙箱（能力面）

**代码证据链（逐层读源码，未凭记忆）**：

1. 本仓调用点：`src/rust/crates/fceux11-lua/src/lib.rs:288-289`
   ```rust
   pub fn new() -> mlua::Result<Self> {
       let lua = Lua::new();
   ```
2. mlua 0.10.5 的 `Lua::new()` 定义（`~/.cargo/registry/src/.../mlua-0.10.5/src/state.rs:187-192`）：
   ```rust
   pub fn new() -> Lua {
       mlua_expect!(
           Self::new_with(StdLib::ALL_SAFE, LuaOptions::default()),
           "Cannot create a Lua state"
       )
   }
   ```
   文档字符串自称「safe subset」，但 `ALL_SAFE` 的定义（`stdlib.rs:79`）是 `StdLib((1 << 30) - 1)` —— **只排除了 `DEBUG`（1<<31）与 `FFI`（1<<30）**，而 `IO`（1<<2）、`OS`（1<<3）、`PACKAGE`（1<<8）**都在其中**。
3. `load_std_libs` 逐个 `requiref` 打开对应库（`mlua-0.10.5/src/state/raw.rs:1337-1346,1400`）：
   ```rust
   if libs.contains(StdLib::IO)  { requiref(state, ffi::LUA_IOLIBNAME, ffi::luaopen_io, 1)?; … }
   if libs.contains(StdLib::OS)  { requiref(state, ffi::LUA_OSLIBNAME, ffi::luaopen_os, 1)?; … }
   …
   if libs.contains(StdLib::PACKAGE) { … }
   ```
4. 本仓依赖的 Lua 版本是 **Lua 5.1.5**（`src/rust/crates/fceux11-lua/Cargo.toml`：`mlua = { version = "0.10", features = ["lua51", "vendored"] }`；`mlua-sys-0.6.8/build/find_vendored.rs:13-14` → `lua_src::Lua51`；`lua-src-547.0.0/lua-5.1.5`）。Lua 5.1 的 `linit.c:18-25` 打开 base/package/io/os/string/table/math/debug。
5. **Lua 5.1 的 base 库自带 `dofile` / `loadfile` / `loadstring`**（`lbaselib.c:450,455,457`），它们**不受 `StdLib` 旗标控制**（base 库总是打开）。`loadstring` 还能加载**预编译字节码**（`lundump.c`）。
6. `os.execute` 在 Lua 5.1 里就是 `system()`（`loslib.c:38-41`）：
   ```c
   static int os_execute (lua_State *L) {
     lua_pushinteger(L, system(luaL_optstring(L, 1, NULL)));
     return 1;
   }
   ```
   `os.remove` / `os.rename`（`loslib.c:44,50`）直接对文件动手。
7. mlua 的“安全措施”只有一处：`disable_c_modules()`（`mlua-0.10.5/src/state.rs:1939-1963`）把 `package.loadlib` 换成报错、并把 package searcher 的第 3/4 项（C 加载器）替换掉。**这只挡住 C 模块，不挡 `io`/`os`，也不挡 `dofile`/`loadfile`/`loadstring`。**

**可达性**：脚本必须被加载。可达路径见 E-02（自动）与 §3.2（用户主动）。

**影响定级说明**：用户主动加载的脚本被视为“可信功能”，所以「脚本能执行命令」本身不等于漏洞。但**引擎没有任何能力边界**，意味着：一次误点（把下载来的 `.lua` 当普通文件打开）、一次脚本投毒、或 E-02 的自动加载，都会直接变成宿主权限的任意命令执行。**这是能力评估的结论，评级 Medium 而非 High**。

### 3.2 E-02 / E-03 —— 自动加载路径

**代码证据**：
- `src/drivers/Qt/fceuWrapper.cpp:1145-1162`（在 `fceuWrapperInit` 内，早于任何 ROM 加载）：
  ```cpp
  #ifdef _S9XLUA_H
      // load lua script if option passed
      g_config->getOption("SDL.LuaScript", &s);
      g_config->setOption("SDL.LuaScript", "");
      if (s.size() > 0)
      {
          QFileInfo fi( s.c_str() );
          if ( fi.exists() )
          {
              s = fi.canonicalFilePath().toStdString();
          }
          FCEU_LoadLuaCode(s.c_str());
      }
  #endif
  ```
  → **每次启动**，只要配置里存着一个存在的 `.lua` 路径，就自动执行。
- `FCEU_LoadLuaCode`（`src/lua-engine.cpp:148-153`）→ `fceux11_lua_init()` + `fceux11_lua_load_script(filename, arg)` → `src/rust/crates/fceux11-lua/src/lib.rs:321-361`（`std::fs::read_to_string(path)` → `lua.load(&script)`）。
- 选项注册：`src/drivers/Qt/config.cpp:758` `config->addOption("loadlua", "SDL.LuaScript", "")` —— **两处键名不一致**（E-03）。
- 其它加载入口（用户主动）：`src/drivers/Qt/LuaControl.cpp:424-437`（对话框 Start 按钮，`scriptPath` 文本框内容直接作为路径）、`src/drivers/Qt/ConsoleWindow.cpp:574-586`（打开 `.lua` 文件）、`src/drivers/Qt/LuaControl.cpp:290-421`（文件对话框，含 `LUA_PATH` 环境变量作为侧边栏）。

**可达性**：E-02 的前提是「攻击者能写入配置文件」。这在「配置目录可写」「配置随分发包附带」「用户从第三方取得整份配置」等场景成立；**在纯本地单机场景下不成立**。因此 E-02 的评级是 Medium 而非 High，且其前提必须写明。

**E-03 待验证**：`addOption` 的两参语义未在本报告范围内读到（属 cpp-core 线的 `src/drivers/Qt/config.cpp`）。若第一参是「内存键」而第二参是「磁盘键」，则 E-02 的磁盘键为 `loadlua`，可达性前提需改写；反之 E-02 的自动加载路径可能是死代码。**标「待验证」，不在本报告中下结论。**

**修复要点**：即使保留自动加载，也必须 (a) 路径限制在基目录/`luaScripts/` 内（用 `std::filesystem::canonical` 后校验前缀，拒绝绝对路径与 `..`）；(b) 每次启动弹窗确认；(c) 加载前把配置键**从磁盘文件**里清掉（当前的 `setOption(...,"")` 只清内存，不清磁盘 ⇒ 下一进程仍会读到）。

### 3.3 E-04 —— `readbyterange` 无上限

`src/rust/crates/fceux11-lua/src/bindings/memory.rs:62-75`：
```rust
"readbyterange",
lua.create_function(|lua, (addr, len): (u32, i64)| {
    if len < 0 { return Ok(mlua::Value::Nil); }
    let mut buf = Vec::with_capacity(len as usize);
    for i in 0..len { … }
```
`len` 只挡负数。`len = 2^40` → `with_capacity(1 TiB)` → 分配失败；release profile `panic = "abort"`（`src/rust/Cargo.toml` `[profile.release]`）⇒ 进程终止。**前提**：恶意或失控脚本。**影响**：宿主 DoS（把脚本的 bug 放大为宿主崩溃）。

### 3.4 E-05 / E-06 —— 未映射区无界增长 与 CpuSet 无界循环

**E-05 证据**：`src/rust/crates/gba-core/src/bus.rs:1203-1206`
```rust
0x000_4000..=0x1FF_FFFF | 0x1000_0000..=0xFFFF_FFFF => {
    tracing::debug!("write on unused memory {address:x}");
    self.unused_region.insert(address, value);
}
```
`unused_region: HashMap<usize, u8>`（`bus.rs:139`）。`write_raw` 先把地址掩到 32 位（`bus.rs:1152-1154`），所以**宿主内存不会越界**（这是本条只评 Low 的原因）。但**条目数无上限**：恶意 ROM 可用 `STR`/DMA 向 `0x0004_0000..=0x01FF_FFFF`（约 32 MiB 段）写入百万级不同地址，每个地址一条 HashMap 条目 ⇒ 数百 MB 级常驻内存。

**E-06 证据**：`src/rust/crates/gba-core/src/cpu/arm7tdmi.rs:1396-1420`（`SWI 0x0C`）
```rust
let count = control & 0x1FFFFF;              // 最多 2 097 151
let word_count = count.div_ceil(8) * 8;
…
for i in 0..word_count { self.bus.write_word((dest + i * 4) as usize, value); }
```
`dest` 来自 r1，攻击者任意 ⇒ 一条指令即可在「未映射段」内写入约 8 MiB 覆盖范围，与 E-05 叠加即得单指令百万级 HashMap 膨胀。

**两者叠加后的可达性**：`.gba` ROM 由用户从不可信来源打开（如 ROM 下载站）⇒ **完全可达**，无需任何用户交互（打开即执行）。影响为**内存耗尽型 DoS**，非内存破坏、非代码执行。

**为何不是 High**：(a) 写入全部经 `bus.write_raw` 的地址掩码，宿主内存不越界；(b) `gba_step_frame` 的每帧步数预算（`src/rust/src/gba/frame.rs:412` `CYCLE_LIMIT = 16 * 280_896`）保证单帧内不会无限循环；(c) 真实硬件同样不检查 `CpuSet` 的目的地址 ⇒ 这是**保真度取舍**，不是实现错误。故评为 Low，但建议登记为已知限制或在 `unused_region` 上加容量上限（**E-05 的修复**即可同时缓解 E-06 的放大效应）。

### 3.5 E-07 —— GBA 存档反序列化的长度/索引不一致（**本次最重要的发现**）

**长度不受控**：`src/rust/crates/gba-core/src/cpu/hardware/internal_memory.rs`
```
147	    working_ram: Vec<u8>,
150	    working_iram: Vec<u8>,
166	    sram: Vec<u8>,
```
三者都是**普通 `Vec<u8>`**（对比同 crate 的 `lcd/memory.rs:91,103,114,124` 已用 `serde_as(as = "Box<[_; 512]>")` 等**固定长度**写法）。serde_json 对 `Vec<u8>` 的长度**完全由文件决定**。

**下游按固定下标索引**（`internal_memory.rs`）：
- 读：`689-691` `self.working_ram[get_unmasked_address(address, 0x00FF_0000, 0xFF00_FFFF, 16, 4) - 0x0200_0000]` —— 下标最大 `0x3FFFF`（256 KiB）；
  `694` `self.working_iram[unmasked - 0x0300_0000]` —— 最大 `0x7FFF`（32 KiB）；
  `706` `self.sram[offset & (self.sram.len() - 1)]`。
- 写：`739` `self.working_ram[address - 0x0200_0000]`；`743`（镜像）；`746` `self.working_iram[address - 0x0300_0000]`；`751`（镜像）；`795-796`
  ```rust
  BackupType::Sram => {
      let masked = (address - 0x0E00_0000) & (self.sram.len() - 1);
      self.sram[masked] = value;
  ```
  —— `sram.len() == 0` 时 `len() - 1` **下溢**。

**加载路径不做长度校验**：`src/rust/src/gba/save.rs:324-335`
```rust
pub fn load(bytes: &[u8]) -> Result<WireState, SaveError> {
    if bytes.len() < 8 || bytes[..4] != SAVESTATE_MAGIC { return Err(SaveError::NotOurs); }
    …
    serde_json::from_slice(&bytes[8..]).map_err(|_| SaveError::Payload)
}
```
→ 只校验魔数与版本；`serde_json::from_slice` 对 `Vec<u8>` 长度不做任何上界。

**应用路径不做长度校验**：`src/rust/src/gba/frame.rs:596-653`（`apply_state`）只校验 **ROM 指纹**（`:606` `if machine.fingerprint != wire.fingerprint { return GBA_ERR_STATE; }`），随后
```rust
610	    let rom = std::mem::take(&mut machine.gba.cpu.bus.internal_memory.rom);
611	    let mut fresh = Box::new(Gba::new(bios::stub(), &rom));
612	    std::mem::swap(&mut fresh.cpu, wire.cpu.as_mut());
613	    machine.gba = fresh;
```
—— **把解码出来的内核整体换上**，其 `working_ram` / `working_iram` / `sram` 就是攻击者给的长度。

**可达性**：
- 入口 `gba_savestate_load`（`src/rust/src/gba/frame.rs:732-753`）由 C++ 侧 `fceu11_gba_savestate_load`（`src/gba_load.cpp:320-342`）调用，后者读用户选中的文件并交给 Rust。
- 该调用点由**用户从对话框加载 GBA 存档**触发（`src/drivers/Qt/ConsoleWindow.cpp:566-573` → `fceu11::LoadStateFile`；GBA 分支在 `src/state.cpp`）。
- **攻击者只需提供一份 GBA 存档文件**（第三方分享的存档、下载站的存档、他人转发的存档），其 JSON payload 的 `working_ram` 换成短数组。

**影响**：
1. 加载本身**成功**（指纹可从同一份合法存档复制，或攻击者对目标 ROM 计算 FNV-1a —— 见 `save.rs:148-154`）；
2. 之后**任意一次**对 `0x0200_0000` 段（EWRAM，ROM 必然访问）的读写即 `Vec` 下标越界 → **panic**；
3. release profile 为 `panic = "abort"` ⇒ **整个模拟器进程立即终止**（不可捕获的 DoS）。注意 `gba_step_frame` 有 `catch_unwind`（`frame.rs:394`），但 `panic="abort"` 下**该 catch 不生效**（源码注释 `save.rs:349-353` 亦自陈此点）。
4. `sram.len() == 0` 另有一条下溢路径（`:795-796`）。

**修复**（见发现表）：在 `apply_state` 里替换内核后**重建**这三个缓冲为固定长度并只拷贝 `min(len, expected)`；或把这三个字段改成固定长度数组（沿用 `lcd/memory.rs` 的 `serde_as` 写法），使长度不符直接解码失败。后者更彻底：把「不可信长度」变成「解码失败」，与 `save.rs:682` 的既有测试「一个外来文件在解码前就被拒绝」保持同一形状。

### 3.6 E-14 —— `AtomicPtr` 引擎指针：文档与实现不一致

**源码自陈**（`src/rust/crates/fceux11-lua/src/lib.rs:28-64`）：
```
1. **Single-threaded Lua execution**: all `fceux11_lua_*` FFI calls
   originate from the emulator thread.  The GUI thread only calls
   `fceux11_lua_init` / `fceux11_lua_shutdown`, …
```
**实际调用拓扑**（逐点核对）：
| 调用点 | 线程 | 证据 |
|---|---|---|
| `fceux11_lua_frame_boundary` | 模拟线程 | `src/fceu.cpp:869`（在 `FCEUPPU_Loop` 内，被 `src/drivers/Qt/fceuWrapper.cpp` 的帧循环调用） |
| `fceux11_lua_call_mem_hook` | 模拟线程 | `src/x6502.cpp:60-126,1085` |
| `fceux11_lua_load_script` | **GUI 线程** | `src/drivers/Qt/LuaControl.cpp:429`（`FCEU_LoadLuaCode`）、`src/drivers/Qt/ConsoleWindow.cpp:579`、`src/drivers/Qt/fceuWrapper.cpp:1160` |
| `fceux11_lua_stop` | **GUI 线程** | `src/drivers/Qt/LuaControl.cpp:443` |
| `fceux11_lua_init` | GUI 线程 | `src/lua-engine.cpp:150`（`FCEU_LoadLuaCode` 内） |
| `fceux11_lua_shutdown` | GUI 线程 | `src/fceu.cpp:681`（`fceu11::Kill` 内） |

**为何当前仍安全**：GUI 侧的调用点全部在 `FCEU_WRAPPER_LOCK()` 内（`LuaControl.cpp:428/442`、`ConsoleWindow.cpp:578`），模拟侧的帧循环也在同一互斥量内（`fceuWrapper.cpp:1646` `fceuWrapperUnLock()` 与帧循环同段）⇒ 两侧**互斥**。但**这份互斥完全来自 C++ 侧的约定，Rust 侧完全不知情**：`get_engine()`（`lib.rs:76-79`）从共享原子读出 `*mut` 并 `as_mut()`，若两个线程同时进入，就有两个同时存活的 `&mut LuaEngine` ⇒ Stacked Borrows UB（源码 `:53-59` 自己承认这一点）。

**结论**：**当前不可达**（评级 Low），但源码注释的「约束」与实际调用图**不一致**，会误导后续维护者以为「只有 init/shutdown 在 GUI 线程」而新增一个无锁调用点。

**修复**：把约束变成机制（`Mutex` 或 owner-thread 断言），并修正注释。

### 3.7 E-08 / E-09 —— 「不适用」的两类边界

- **E-08**：`CartridgeHeader::new` 的 `.expect()`（`cartridge_header.rs:237,244,272,279,286,291,298`）需要 ROM < `0xE0` 字节；而唯一的生产入口 `gba_load_rom_bytes` 先过 `MIN_CARTRIDGE = 0x200`（`src/rust/src/gba/frame.rs:74,269`）⇒ **不可达**。注意 `src/rust/src/gba/fixtures.rs:116` 的注释亦承认 vendor 的 `CartridgeHeader::new` 会切到 `0xE4`。
- **E-09**：`bus.rs` 的 `read_raw`/`write_raw` 对整个 32 位地址空间逐段有落点；`internal_memory::read_at` 只被译码表的三类窗口调用，其 `unimplemented!()`（`:728`）与 `rom_window_offset` 的 `unreachable!()`（`:443`）在这三类窗口内不可达。**建议**（非缺陷）把 `unimplemented!` 换成「返回 0 + 日志」，避免将来新增译码窗口时把 panic 引进热路径。

### 3.8 E-10 —— BitUnPack 的分配量

`src/rust/src/gba/swi/mod.rs:439` `source_len: cpu.read_half_word(desc, false) as u16`（半字 ⇒ ≤ 0xFFFF）→ `:476` `vec![0u8; source_len]`（≤ 64 KiB）→ `:481` `vec![0u32; required_words(info)]`。输出字数由源长度与位宽共同决定，量级在数十 KiB～数百 KiB。**无宿主内存破坏**（写入走总线，地址掩 32 位）。评为 Low 的理由是「分配量有界且小」，主要价值是提示：与 E-05 叠加时同样会加速 `unused_region` 增长。

### 3.9 E-11 / E-12 / E-13 —— 测试基础设施

- **E-13（`Command::new` + `.args()`）**：**无命令注入**。`std::process::Command` 的参数数组不经 shell 解析，`input.binary`/`input.args` 只能变成「执行哪个程序 + 传什么参数」。`input.binary` 允许含 `/` 或 `\`（`subprocess.rs:80-82`）⇒ 理论上可指向任意路径的可执行文件，但这需要**改写 `tests.json`**，属仓库维护者权限，不是不可信文件输入面。`working_dir` 只设 `current_dir`。**结论：不适用（对不可信输入）**。
- **E-11（`std::system` / `_popen`）**：命令中的三个变量全部是「构建期常量」或「自身路径」：自身 exe（`std::filesystem::absolute(argv[0])`）、源码里写死的临时文件名（`"f01_probe_tmp_" + sc.name + ".txt"`，`sc.name` 是字面量）、`GetModuleFileNameA` 的自身路径。**没有任何一个来自 ROM/存档/Lua** ⇒ **无注入路径**。但 `quote_arg`（`mapper_f01_test.cpp:87-89`）只是 `"` + s + `"`，**不转义**内部 `"`、也不处理 cmd 元字符（`%`/`&`/`|`/`^`）⇒ 若构建目录路径含 `"`，命令会被 cmd 重新解析 ⇒ **自伤型**故障（非攻击面）。评为 Low 且「不适用（对不可信输入）」是准确的表述。
- **E-12（`freopen` 重定向）**：目标文件名 = `temp_dir()/kagami_lua_<pid>_<script_basename>.{out,err}`。`script_base_name`（`runner/lua.rs:185-188`）按最后一个 `/`/`\` 切分 ⇒ 不含分隔符 ⇒ **无路径穿越**。残留问题是「可预测的临时文件名」（同 PID 下同用户进程可抢占/读取输出）⇒ 信息泄露面很小，且输出是脚本的断言文本。评为 Low / 不适用。

---

## 4) 已核查、未发现问题的清单（三态结论：已核查 / 发现 / 不适用）

### 4.1 「已核查，未发现」

| 项 | 范围 | 结论与证据 |
|---|---|---|
| A-1 | GBA 解压 SWI（LZ77 / RLE / Huffman）的边界 | **已核查**。`src/rust/src/gba/swi/decompress.rs`：`check_output_len`（`:93-101`）拒绝 0 与 > 16 MiB；`Window::get`（`:212-217`）拒绝 `distance == 0 || distance > written`（回指窗口起点之前 → `BackReferenceBeforeStart`）；`lz77_decompress`（`:663-681`）与 `rl_decompress`（`:704-732`）在写入前检查 `written/produced >= output_len` ⇒ `OutputOverrun`；Huffman 的 `element_bits` 必须整除 32（`:541`）且树索引用 `.get()` + `BadTree`（`:574,596`）⇒ 无越界。**失败时目的区完全未被触碰**（`finish()` 丢弃 pending，`decompress.rs:323-328`）。**未发现越界写/无限循环/整数溢出**。 |
| A-2 | GBA 存档的**魔数、版本、未知字段**拒绝 | **已核查**。`src/rust/src/gba/save.rs:325-334`：魔数不符 → `NotOurs`；版本 > 当前 → `FutureVersion`；`WireState`/`RomFingerprint` 均标 `#[serde(deny_unknown_fields)]`（`:124,236`）⇒ 核心改了字段名会让解码**失败**而不是被忽略（`:682` 有对应测试）。**未发现解析器宽松接受**。（长度问题见 E-07） |
| A-3 | GBA 存档的**栈需求**与解码线程 | **已核查**。`save.rs:101-106` `CODEC_STACK = 16 MiB`；`load_on_worker`（`:355-362`）在**独立线程**上解码并 `join()` ⇒ 解码溢出的是专用栈，不是调用者的 1 MiB `QThread` 栈。**未发现栈溢出**。（release `panic="abort"` 下的行为已在 E-07 中计入） |
| A-4 | GBA 存档的**ROM 归属校验** | **已核查**。`save.rs:123-146` 指纹 = `game_code` + `marker_code` + `rom_len` + 全 ROM 的 FNV-1a；`frame.rs:606` 在替换内核**之前**比对，不符即 `GBA_ERR_STATE` 且不动现有机器。**未发现跨卡带还原**。 |
| A-5 | GBA 电池（SRAM/Flash/EEPROM）的**长度校验** | **已核查**。`gba_battery_read`（`frame.rs:967-985`）在 `cap < data.len()` 时返回 `GBA_ERR_CAPACITY` ⇒ **不会**写超调用方缓冲区；`gba_battery_write`（`:998-1017`）在 `backup_type == None` 时拒绝（不猜介质）；`load_battery`（`internal_memory.rs:303-310`）按 `min(len, sram.len())` 拷贝，EEPROM 增长被 `EEPROM_MAX = 0x2000` 封顶。**未发现越界拷贝**。 |
| A-6 | GBA `gba_load_rom` 的**空指针与短 ROM** | **已核查**。`frame.rs:252-254` 拒空指针；`:269` 拒 `< MIN_CARTRIDGE`；`:260` 的 `from_utf8_unchecked` 只作用于 `read_c_string` 截断的 C 字符串。**未发现越界**。 |
| A-7 | GBA 总线的**宿主内存安全** | **已核查**。`bus.rs:1152-1154` 写路径先把地址掩到 32 位；`:1581,1616,1648,1686` 读/写路径对字/半字做对齐修正；所有读写的落点是**模拟器自身的数组**（`working_ram`/`working_iram`/`video_ram`/`obj_attributes`/调色板）且下标经 `get_unmasked_address` 归一到有效范围。**未发现越出模拟器内存的读写**（E-05/E-07 是*长度/条目数*问题，不是*地址*越界）。 |
| A-8 | GBA CPU 的**桶形移位 / 乘法 / 除法边界** | **已核查**。桶形移位（`arm/alu_instruction.rs:287-405`）：`LSL/LSR` 用 `u64` 中间量处理 32 位边界，`ROR` 对 >32 的移位量做 `%32` 并把 0 归一到 32（`:364-372`）；`ASR` 的 ≥32 情况取符号位（`:346-356`）。乘法（`arm/operations.rs:1197-1229,1231-1270`）用 `overflowing_mul` / `u64` 中间量 ⇒ 无 panic、无 UB。除法（`arm7tdmi.rs:1261-1299`）显式处理**分母为 0**（返回 0/0/0 而非 panic）。**未发现越界、除零 panic 或整数溢出**。 |
| A-9 | GBA ARM **块传输（LDM/STM）** 与 Thumb 半字对齐 | **已核查**。`arm/operations.rs:912-1054`：`reg_list.count_ones()` 决定写回量、`wrapping_add/sub` 计算最终基址（无溢出 panic）、空列表按 64 字节偏移的特例处理、基址在列表中时的写回值区分「首个/非首个」；测试覆盖 `test_block_transfer_*`（`:3746-4060`）。Thumb/ARM 半字读取的**奇偶对齐**由 `arm7tdmi.rs:1100-1121` 的 `rotation = (address & 1) * 8` + `rotate_right` 实现，并按对齐与否分别做 16/8 位符号扩展；字读取的对齐旋转在 `:1123-1130`。**未发现越界或错位**。 |
| A-10 | GBA SWI **unfilter / affine / ram_reset** | **已核查**。`swi/mod.rs:366-378` 对 diff-unfilter 的 size 做零值、上限（`MAX_BLOCK`）、单位整除、半字对齐四重拒绝，目的区在拒绝时**完全未被触碰**；`serve_bg_affine_set`（`:499-525`）与 `serve_obj_affine_set`（`:536-557`）按固定 stride 走；`serve_register_ram_reset`（`:722+`）按 flags 清零并保留 BIOS 尾。**未发现越界写**。 |
| A-11 | GBA **单帧步数预算** | **已核查**。`src/rust/src/gba/frame.rs:412-419`：`CYCLE_LIMIT = 16 * 280_896`，到界即返回 ⇒ **恶意 ROM 不能靠死循环把模拟器挂住**。**未发现无限循环 DoS**（内存型 DoS 见 E-05/E-06）。 |
| A-12 | GBA 的**panic 处理**与诊断钩子 | **已核查**。`gba_step_frame`（`frame.rs:392-445`）用 `catch_unwind` 捕获核心 panic 并**毒化恢复**机器槽位（返回 `GBA_ERR_STATE`）；`install_diagnostic_hooks`（`src/rust/src/gba/mod.rs:74-103`）只把 panic 文本**追加**到 `FCEUX11_DIAG_LOG` 指定的**本地文件**，不外发。**未发现隐藏外发通道**。 |
| A-13 | Lua 引擎的**内存 hook 地址**与回调 | **已核查**。`bindings/memory.rs:114-146`：`registerwrite`/`registerread`/`registerexec` 的地址是 `u32`，直接作为 `HashMap` 键；`register_mem_hook`（`lib.rs:447-463`）在注册后调用 `fceux11_lua_recalculate_mem_hook_regions` 让 C++ 侧重算区域。C++ 侧 `lua-engine.cpp:438-467` 用 `TieredRegion` 做快速排除，`Contains` 语义为「区间相交」。**未发现越界**（Rust 侧不按地址直接访问模拟器内存，只做键匹配）。注意：`call_mem_hook`（`lib.rs:465-471`）按**精确地址**匹配，未做区间展开 ⇒ 是功能限制，不是安全问题。 |
| A-14 | Lua FFI 的**栈平衡** | **已核查**。mlua 的 `Function::call` / `Thread::resume` 内部自带 `StackGuard`（`mlua-0.10.5/src/state/raw.rs:322`）与配对的 pop；本仓的回调一律用 `entry.func.call::<()>(())` 并忽略返回值（`lib.rs:403,430,468`）⇒ 不存在本仓侧的 push/pop 不配对。**未发现栈失衡**。 |
| A-15 | Lua 引擎的 **GC 与生命周期** | **已核查**。回调以 `RegistryKey` 持有（`lib.rs:225-228,440-443,453-458`），避免被 GC 回收；`fceux11_lua_init`（`lib.rs:561-586`）用 `AtomicPtr::swap` **回收**旧引擎（修掉了 `Box::into_raw` 的泄漏），`fceux11_lua_shutdown`（`:597-606`）释放整个 `Lua` 状态与 registry key；`ffi_stubs.rs` 全部是**测试专用**桩（`#[cfg(any(test, feature = "ffi-stubs"))]`，`lib.rs:12-13`），生产 rlib 不含。**未发现 use-after-free / 泄漏**（原子指针的线程问题见 E-14）。 |
| A-16 | GBA 与 Lua crate 的**网络 / 进程 / 隐藏后门** | **已核查**。在 `src/rust/src/gba/**`、`src/rust/crates/gba-core/**`、`src/rust/crates/fceux11-lua/**` 中穷举 `TcpStream` / `UdpSocket` / `reqwest` / `curl` / `socket` / `Command::new` / `std::process` ⇒ **零命中**。唯一的文件写入是 GBA 电池/存档（用户目录）与 `FCEUX11_DIAG_LOG` 指定的本地诊断日志。**未发现隐藏网络通道、隐藏文件写入或刻意后门**。 |
| A-17 | GBA **decoupling 白名单守卫**的有效性 | **已核查**（守卫是**测试**而非运行时机制，见下）。`src/rust/src/gba/decoupling.rs:250-301` 的 `strip_comments_and_literals` 先剔除注释与字符串字面量（因此「新增一条注释提到 GBA」**不会**绕过，但也**不会**被发现）；`mentions_gba`（`:367-370`）匹配 `gba_`/`fceu11_gba`/`GbaLoad`/`gba_load`/`Gba` 五个模式 —— **大小写敏感**，故 `GBA_`/`GbaCore` 之类的写法**可以绕过**（这正是该守卫「测量作者是否愿意改写注释」的已知代价，源码 `:57-64` 自陈）。**绕过方式确实存在**：用一个**新的大小写变体**命名 GBA 相关的 C++ 成员/函数（如 `GBA_State`）即可让白名单守卫保持绿。**这属于「架构守卫」而非安全边界**（守卫的目的是维持解耦，不是防攻击），故仅登记、不列发现。 |
| A-18 | GBA C++ 桥的**缓冲区与错误处理** | **已核查**。`src/gba_load.cpp`：存档保存走「2 MiB 首次猜测 + `GBA_ERR_CAPACITY` 时按 `*out_written` 精确重试一次」（`:293-303`）；载入先判空再交给 Rust（`:324-334`），失败由 Rust 的指纹/魔数校验拒绝并打印错误；电池读写经 `gba_battery_size`/`gba_battery_read` 的容量检查。`read_file`/`write_file`（`:139-158`）用 `std::ifstream`/`ofstream` 且检查 `is_open()`/`good()`。**未发现越界或未检查的错误码**。 |
| A-19 | GBA **音频环 / RTC / overlay** | **已核查**。音频为 `rtrb` 无锁环（`gba.rs:111-115`、`frame.rs:641-647`），生产/消费分离且带 underrun 计数；RTC 固定/释放走 `gba_rtc_time`（`frame.rs:755+`）；overlay 帧缓冲为固定 `FRAME_BYTES` 且 `gba_frame_buffer` 先校验 `cap`（`frame.rs:342-345`）。**未发现越界或数据竞争**（音频环本身无锁但为 SPSC 使用）。 |
| A-20 | Lua 的 **script/arg 传递**与 `arg` 表 | **已核查**。`lib.rs:321-361`：路径经 `std::fs::read_to_string` 读取（失败 → `mlua::Error::external`），`arg` 以只读表形式放入全局（`:324-328`）。`fceux11_lua_load_script`（`:608-628`）对 `path` 用 `CStr::from_ptr`（要求 NUL 结尾，由 C++ 保证）。**未发现缓冲区问题**。 |

### 4.2 「发现」（见 §2 表，摘要）

E-01 Lua 无沙箱（io/os/package/dofile/loadfile/loadstring）· E-02 Lua 自动加载路径 · E-03 配置键名不一致（待验证）· E-04 `readbyterange` 无上限 · E-05 `unused_region` 无界增长 · E-06 `CpuSet/CpuFastSet` 无界计数 · E-07 **GBA 存档反序列化长度/索引不一致（Medium）** · E-08 `CartridgeHeader` panic（不可达）· E-09 总线 panic 边界（不可达）· E-10 BitUnPack 分配量 · E-11 `std::system` 转义（不可达）· E-12 `freopen` 临时文件名 · E-13 子进程命令行（无注入）· E-14 `AtomicPtr` 线程安全文档/实现不一致

### 4.3 「不适用」

- GBA 侧所有**仅在 ROM 长度 < 0xE0 或总线译码表外**才可达的 panic（E-08、E-09）。
- 测试基础设施里所有**只接受仓库维护者可控输入**的命令执行点（E-11、E-13）。
- `freopen` 临时文件的**路径穿越**（E-12）——basename 提取已排除。

---

## 5) 覆盖文件清单

### 5.1 `src/rust/crates/gba-core/**`（已读）
`src/lib.rs` · `src/gba.rs` · `src/bus.rs`（`read_raw`/`write_raw`/`read_byte`/`write_byte`/`read_word`/`write_word`/`read_half_word`/`write_half_word`/`run_dma_block`/`check_and_execute_dma`/各 `*_raw` 子函数/`TieredRegion` 不属本 crate） · `src/bitwise.rs` · `src/cartridge_header.rs`（全） · `src/ring_buffer.rs`（接口） · `src/cpu/arm/{mod,instructions,operations,alu_instruction,mode}.rs` · `src/cpu/thumb/{mod,instruction,operations,alu_instructions,mode}.rs` · `src/cpu/{arm7tdmi,condition,cpu_modes,flags,psr,register_bank,registers}.rs` · `src/cpu/hardware/{mod,internal_memory,dma,interrupt_control,keypad,rtc,serial,sound,timers}.rs` · `src/cpu/hardware/lcd/{mod,lcd,registers,memory,object_attributes,layers,point}.rs` · `src/cpu/hardware/lcd/layers/{layer_0,layer_1,layer_2,layer_3,layer_obj}.rs` · `src/render/mod.rs`

### 5.2 `src/rust/src/gba/**`（已读）
`mod.rs` · `frame.rs`（`gba_load_rom`/`gba_savestate_save`/`gba_savestate_load`/`gba_battery_*`/`gba_frame_buffer`/`apply_state`/`encode_machine`/`gba_step_frame`/`gba_rtc_time`） · `save.rs`（`save`/`load`/`load_on_worker`/`RomFingerprint`/`WireState`/`SaveError`/`CODEC_STACK`） · `audio.rs`（`AudioState`/`configure_rate`/ring 接口） · `rtc.rs` · `overlay.rs` · `waitprobe.rs` · `cartprobe.rs`（头部与预算规则） · `bios.rs`（`stub()`） · `ffi.rs`（ABI 注释与导出清单） · `decoupling.rs`（全） · `gate.rs`（全） · `swi/mod.rs`（`dispatch`/`serve_*`/`Swi` 枚举） · `swi/decompress.rs`（全） · `swi/bitunpack.rs` · `swi/unfilter.rs` · `swi/affine.rs` · `swi/checksum.rs` · `swi/ram_reset.rs` · `swi/trig.rs` · `swi/wait.rs` · `fixtures.rs` + `fixtures/{backup,guards,lcd,oam,oam_priority,rom,swi}.rs`

### 5.3 C++ 侧
`src/gba_load.cpp`（全） · `src/lua-engine.cpp`（`FCEU_LoadLuaCode`/`FCEU_LuaFrameBoundary`/`CallRegisteredLua*`/`TieredRegion`/`CalculateMemHookRegions`） · `src/fceulua.h` · `src/fceu.cpp`（`:660-690,860-895`） · `src/x6502.cpp`（hook 调用点） · `src/drivers/Qt/LuaControl.cpp`（`:280-446`） · `src/drivers/Qt/fceuWrapper.cpp`（`:1140-1170,1273-1362,1585-1680`） · `src/drivers/Qt/fceuWrapper.h` · `src/drivers/Qt/ConsoleWindow.cpp`（`:560-600`） · `src/drivers/Qt/config.cpp`（`:750-800`） · `src/drivers/Qt/main.cpp`（`:630-700,750-820`） · `src/CMakeLists.txt`（`:142`，`-D_S9XLUA_H`）

### 5.4 Lua crate
`src/rust/crates/fceux11-lua/Cargo.toml` · `src/lib.rs`（全） · `src/ffi_stubs.rs`（全） · `src/bindings/{mod,bit,debugger,emu,gui,input,joypad,memory,movie,ppu,rom,savestate,sound,zapper}.rs` · `src/auxlib.lua`
**外部只读参考**（cargo registry，非本仓）：`mlua-0.10.5/src/{state.rs,state/raw.rs,stdlib.rs,chunk.rs}` · `mlua-sys-0.6.8/src/{lua51/*}` · `lua-src-547.0.0/lua-5.1.5/src/{linit.c,lbaselib.c,loslib.c,liolib.c,loadlib.c}`

### 5.5 测试基础设施
`src/rust/crates/f11qa/Cargo.toml` · `build.rs` · `src/lib.rs` · `src/main.rs` · `src/bin/rom_runner.rs`（`:180-260`） · `src/cli/{mod,args,run_direct,run_report,run_subprocess}.rs` · `src/config_store.rs` · `src/core/{mod,config,error}.rs` · `src/manifest/{mod,filter,parser,schema}.rs` · `src/oracle/{mod,hardware,regression}.rs` · `src/report/{mod,baseline,grade,matrix,pdf}.rs` · `src/runner/{mod,blargg,direct,lua,mapper_byte_diff,rom_regression,savestate_regression,scheduler,test_helpers}.rs` + `src/runner/mapper_cases/*` · `src/adapter/{mod,direct,subprocess,trait_def}.rs` · `src/state_facade.rs` · `src/pixbuf_pool.rs` · `src/rom_protocol.rs` · `tests/f11qa/**`（`boards/*`、`core/*`、`crash_once_test.cpp`、`crash_dump_test.cpp`、`config_store_test.cpp`、`diagnostics_report_test.cpp`、`driver/*` 等）

### 5.6 未覆盖（明确说明）
- `src/rust/crates/gba-core/src/render/mod.rs` 与 `src/ring_buffer.rs` 仅读接口，未逐行审计（渲染路径无外部字节直接进入，故风险低）。
- `src/auxlib.lua` 仅确认存在，未逐行读（它是**宿主提供的**辅助库，非不可信输入面）。
- `src/rust/src/gba/fixtures/**` 只读断言，未逐条验证（测试夹具，非产品路径）。
- `src/rust/crates/f11qa/src/report/pdf.rs` 与 `src/oracle/hardware.rs` 未逐行读（输出侧，无外部字节直达内存）。

---

## 6) 要点摘要

覆盖 GBA 核心（cpu/arm、cpu/thumb、hardware/lcd、bus、internal_memory）、GBA 应用层（frame/audio/save/swi/**/cartprobe/bios/ffi/decoupling/gate/fixtures）、`src/gba_load.cpp`、Rust Lua 引擎（lib.rs + bindings/**）、`src/lua-engine.cpp`、Qt 脚本加载路径，以及 f11qa 与 `tests/f11qa` 的命令构造。全部为静态只读分析，未编译、未运行、未改产品文件。

**最重要 5 条**：

1. **E-07（Medium）** —— GBA 存档反序列化把 `working_ram`/`working_iram`/`sram` 作为任意长度的 `Vec<u8>` 从 JSON 读入，而总线按固定下标直接索引（`internal_memory.rs:689-696,739-751,795-796`），`apply_state`（`frame.rs:596-613`）只校验 ROM 指纹、不校验内存长度。一份恶意 GBA 存档即可让加载**成功**，随后任一次 EWRAM 访问下标越界 → panic → release `panic="abort"` ⇒ **模拟器进程终止**。修复：解码后按固定长度重建这三个缓冲并只拷贝 `min(len, expected)`，或改用 `serde_as` 固定数组（`lcd/memory.rs` 已有此先例）。
2. **E-01（Medium）** —— `Lua::new()`（`lib.rs:289`）加载 `StdLib::ALL_SAFE`，**包含 `io`/`os`/`package`**；Lua 5.1 base 库另带 `dofile`/`loadfile`/`loadstring`（mlua 只挡 C 模块）。脚本因此拥有 `os.execute`（= `system()`）、任意文件读写删除能力，**引擎无任何沙箱**。mlua 0.10.5 `state.rs:187-192` + `stdlib.rs:79` + lua-src 547.0.0 `linit.c:18-25`/`lbaselib.c:450-457`/`loslib.c:38-41` 逐层可证。
3. **E-02（Medium）** —— `SDL.LuaScript` 在**每次启动时自动执行**其中的 `.lua`（`fceuWrapper.cpp:1145-1162`），把 E-01 从「用户主动加载」变成「持久化任意命令执行」；且当前 `setOption(...,"")` 只清内存不清磁盘，跨进程仍会读到。
4. **E-05/E-06（Low）** —— 总线把未映射区写入记入**无界 `HashMap`**（`bus.rs:1203-1206`），恶意 ROM 可借 `CpuSet/CpuFastSet`（`arm7tdmi.rs:1347-1420`，计数取自寄存器 `& 0x1FFFFF`）在一条指令内撑出百万级条目 ⇒ **内存耗尽 DoS**（宿主内存不越界，因总线掩 32 位）。
5. **E-14（Low）** —— `AtomicPtr<LuaEngine>` 的线程安全注释与实际调用图**不一致**（注释称 GUI 线程只调 init/shutdown，实际 GUI 线程还调 `load_script`/`stop`）。当前因 `FCEU_WRAPPER_LOCK` 互斥而不可达，但 Rust 侧无任何防护，约束仅存在于注释中。
