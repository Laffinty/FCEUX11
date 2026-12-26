# P0 清点脚本（探针脚本，非产品代码）
#
# 用途：mapper 全量 Rust 迁移计划（docs/plans/FCEUX11-mapper全量Rust迁移-构建计划-2026-12-26.md）
#       的 P0 交付物 ①②③⑤ 的产出器：逐板矩阵 / 档位定案 / 容量需求表 / 计数核对。
#
# 口径（写死在本文件里，便于复核与反查）：
#   * 「严格 Init 定义」= 形参表后紧跟 '{' 的 'void <name>Init(CartInfo *)' 定义。
#     声明（';' 结尾）一律不算 —— 这正是 r2 把 mapper 406 误判成 legacy 的根因
#     （registry.cpp 的声明遮蔽了 mapper_mmc3_rust.cpp 的定义）。
#   * 「Rust 后端」= 函数体里调用了 Rust 桥（fceu11:: / *RustInit(））。
#     C++ 侧的引擎接线（SetupCartPRGMapping / AddExState 等）允许存在，
#     对应不变式「已迁路径 C++ 残留只准是引擎接线」。
#   * 「已注册」= 该 Init 符号出现在 src/ines_bmap.h 或 src/unif_bmap.h 的注册表里。
#   * 「安装」≠ 「出现」：GameHBIRQHook / set_map_irq_hook / PPU_hook 只认
#     赋值/调用的安装点，不认注释与纯文本出现（mmc5.cpp:970 是注释；90.cpp 只装 hook2）。
#
# 两法交叉（R12）：
#   法一「注册表驱动」—— 从两张注册表出发，解析符号 → 严格定义 → 判定后端，产出「面级」计数。
#   法二「定义驱动」—— 全仓枚举严格定义，按函数体独立判定后端，产出「符号级」集合。
#   两法的 legacy 符号集合必须逐字相等；不等即退出码非 0（这是 r2/r1 两次自身出错的防线）。
#
# 用法：
#   python scripts/mapper_audit/mapper_legacy_audit.py --out build/mapper_audit
#   python scripts/mapper_audit/mapper_legacy_audit.py --self-test
#   python scripts/mapper_audit/mapper_legacy_audit.py --expect-baseline
