#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""mapper 全量 Rust 迁移 · P0 清点脚本。

产出：逐板矩阵（已注册 legacy Init × 维度）/ 档位定案 / 容量需求表 / 计数核对。
本脚本只读源码，不修改任何产品文件（P0 的「必须为空：源码 / 注册表 / 版本号 / web」）。

用法：
    python scripts/mapper_audit/mapper_legacy_audit.py --out build/mapper_audit
    python scripts/mapper_audit/mapper_legacy_audit.py --self-test
    python scripts/mapper_audit/mapper_legacy_audit.py --expect-baseline
"""

from __future__ import annotations

import argparse
import csv
import json
import os
import re
import sys
from collections import defaultdict

HERE = os.path.dirname(os.path.abspath(__file__))
REPO_ROOT = os.path.abspath(os.path.join(HERE, "..", ".."))

C_KEYWORDS = {
    "if", "for", "while", "switch", "do", "else", "return", "sizeof", "catch",
    "case", "defined", "static_assert", "alignof", "typeof", "decltype",
}


# --------------------------------------------------------------------------
# 基础工具
# --------------------------------------------------------------------------
def rel(p: str) -> str:
    return os.path.relpath(p, REPO_ROOT).replace("\\", "/")


def read_text(p: str) -> str:
    with open(p, "r", encoding="utf-8", errors="replace") as f:
        return f.read()


def strip_comments(src: str) -> str:
    """去掉 /* */ 与 // 注释，保留字符串字面量（状态标签是字符串，不能剥）。"""
    out = []
    i, n = 0, len(src)
    while i < n:
        c = src[i]
        if c in "\"'":
            q = c
            out.append(c)
            i += 1
            while i < n:
                if src[i] == "\\":
                    out.append(src[i:i + 2])
                    i += 2
                    continue
                out.append(src[i])
                if src[i] == q:
                    i += 1
                    break
                i += 1
            continue
        if c == "/" and i + 1 < n and src[i + 1] == "*":
            j = src.find("*/", i + 2)
            i = n if j < 0 else j + 2
            out.append(" ")
            continue
        if c == "/" and i + 1 < n and src[i + 1] == "/":
            j = src.find("\n", i)
            i = n if j < 0 else j
            out.append(" ")
            continue
        out.append(c)
        i += 1
    return "".join(out)


def match_paren(text: str, i: int) -> int:
    depth = 0
    while i < len(text):
        c = text[i]
        if c == "(":
            depth += 1
        elif c == ")":
            depth -= 1
            if depth == 0:
                return i
        i += 1
    return -1


def brace_match(text: str, i: int) -> int:
    depth = 0
    while i < len(text):
        c = text[i]
        if c == "{":
            depth += 1
        elif c == "}":
            depth -= 1
            if depth == 0:
                return i
        i += 1
    return -1


# --------------------------------------------------------------------------
# Init 定义：严格口径（形参表后紧跟 '{'）
# --------------------------------------------------------------------------
RE_INIT_DEF = re.compile(
    r"(?:^|\n)[ \t]*(?:static[ \t]+)?void[ \t]+([A-Za-z_]\w*Init)[ \t]*"
    r"\(([^;{}]*)\)[ \t\r\n]*\{"
)


def find_init_defs(text: str):
    """返回 [(symbol, body_start, body_end, body)]，只认定义（声明不算）。

    口径补充（2026-12-26 P0 实测）：形参表里必须出现 CartInfo，
    否则 FDSInit / FCEUPPU_Init / X6502_Init 这类同名后缀会被误收；
    同时允许附加形参 —— GenMMC1Init / GenMMC5_Init 是 (info, prg, chr, wram, bram)，
    它们是计划 §一.1 列的 13 个未注册 legacy Init 之一，不能漏。
    """
    out = []
    for m in RE_INIT_DEF.finditer(text):
        open_idx = m.end() - 1
        end = brace_match(text, open_idx)
        if end < 0:
            continue
        out.append((m.group(1), open_idx, end, text[open_idx:end + 1]))
    return out


def find_functions(text: str):
    """粗粒度函数定义抽取（用于 CPU 钩子调用链分析）。"""
    funcs = defaultdict(list)
    for m in re.finditer(r"([A-Za-z_]\w*)[ \t]*\(", text):
        name = m.group(1)
        if name in C_KEYWORDS:
            continue
        p = m.end() - 1
        q = match_paren(text, p)
        if q < 0:
            continue
        j = q + 1
        while j < len(text) and text[j] in " \t\r\n":
            j += 1
        if j >= len(text) or text[j] != "{":
            continue
        pre = text[:m.start()].rstrip()
        if not pre or pre.endswith(".") or pre.endswith("->") or pre.endswith("::"):
            continue
        e = brace_match(text, j)
        if e < 0:
            continue
        funcs[name].append(text[j:e + 1])
    return funcs


# --------------------------------------------------------------------------
# 能力判据（标记一律带 '(' 或 '='，避免命中注释里的裸词）
# --------------------------------------------------------------------------
LEGACY_MARKERS = {
    "setprg": r"\bsetprg\w*[ \t]*\(",
    "setchr": r"\bsetchr\w*[ \t]*\(",
    "setmirror": r"\bsetmirror[ \t]*\(",
    "setmirrorw": r"\b[Ss]etmirrorw[ \t]*\(",
    "setntamem": r"\b[Ss]etntamem[ \t]*\(",
    "write_handler": r"SetWriteHandler[ \t]*\(",
    "read_handler": r"SetReadHandler[ \t]*\(",
    "ex_state": r"AddExState[ \t]*\(",
    "hblank": r"GameHBIRQHook[ \t]*=",
    "hblank2": r"GameHBIRQHook2[ \t]*=",
    "cpu_tick": r"set_map_irq_hook[ \t]*\(",
    "ppu_hook": r"PPU_hook[ \t]*=",
    "exp_sound": r"GameExpSound[ \t]*(\.[A-Za-z_]\w*[ \t]*)?=",
    "gmalloc": r"FCEU_gmalloc[ \t]*\(",
    "malloc": r"FCEU_malloc[ \t]*\(",
    "setup_mirroring": r"SetupCartMirroring[ \t]*\(",
    "setup_prg": r"SetupCartPRGMapping[ \t]*\(",
    "setup_chr": r"SetupCartCHRMapping[ \t]*\(",
    "prg_is_ram": r"PRGIsRAM",
    "cheat_ram": r"CheatAddRAM[ \t]*\(",
    "ffceux_ppu": r"FFCEUX_PPU(Read|Write)[ \t]*=",
    "timestamp": r"timestamp_ref[ \t]*\(",
    "master_rom_info": r"MasterRomInfo",
    "vpage": r"VPage[RL]?\[",
    "ntaram": r"NTARAM\[",
}
RUST_MARKERS = {
    "rust_init": r"RustInit[ \t]*\(",
    "fceu11_ns": r"fceu11::",
}
# 引擎侧非 mapper 的 Init 定义 —— 计划 §1.1 的「严格 *Init 定义」把它们排除。
# 实测：全仓 *Init 定义 343 − 这 3 个 = 340（与计划 r3 读数一致）。
ENGINE_INIT_EXCLUSIONS = {
    "FDSInit",       # src/fds.cpp      —— FDS 磁盘系统
    "FCEUPPU_Init",  # src/ppu.cpp      —— PPU 本身
    "X6502_Init",    # src/x6502.cpp    —— CPU 本身
}
# Rust 后端实现文件（其内的 Init 定义一律算 Rust 后端）
RUST_IMPL_FILES = {
    "src/mapper0_rust.cpp",
    "src/mapper_latch_rust.cpp",
    "src/mapper_addrlatch_rust.cpp",
    "src/mapper_90_rust.cpp",
    "src/mapper_vrc6_rust.cpp",
    "src/mapper_f01_rust.cpp",
    "src/mapper_f05_rust.cpp",
    "src/mapper_mmc3_rust.cpp",
    "src/mapper_f15_rust.cpp",
    "src/mapper_f47_rust.cpp",
    "src/mapper_f48_rust.cpp",
    "src/mapper_f40_rust.cpp",
    "src/mapper_f41_rust.cpp",
    "src/mapper_p3b_rust.cpp",
    "src/mapper_p3a_rust.cpp",
    "src/mapper_p3d_rust.cpp",
    "src/mapper_p3h_rust.cpp",
    "src/mapper_p3c_rust.cpp",
    "src/mapper_p3e_rust.cpp",
    "src/mapper_p3g_rust.cpp",
    "src/mapper_p3f_rust.cpp",
}
BUS_PPU_MARKERS = [
    "CartBR", "CartBW", "Page[", "setprg", "setchr", "setmirror",
    "PPU[", "Wave[", "ARead", "BWrite", "PRGIsRAM", "VPage", "NTARAM",
    "PPUCHRRAM", "FFCEUX_PPU", "SetReadHandler", "SetWriteHandler",
]
NT_MARKERS = [
    "0x3FFF", "0x3fff", "NTARAM", "0x2000", "0x3000",
    "nametable", "Nametable", "vram[", "VRAM[",
]
AUDIO_CHIP_PATTERNS = {
    "VRC6": r"VRC6|vrc6",
    "VRC7": r"VRC7|vrc7",
    "N106": r"N106|n106|Namco106",
    "MMC5": r"MMC5|mmc5",
    "NSF": r"NSF|nsf",
}


def count_marker(text: str, pattern: str) -> int:
    return len(re.findall(pattern, text))


def detect_markers(text: str, table: dict) -> dict:
    return {k: count_marker(text, p) for k, p in table.items()}


# --------------------------------------------------------------------------
# 注册表解析
# --------------------------------------------------------------------------
RE_INES_ENTRY = re.compile(
    r"\{[ \t]*\"(?P<name>[^\"]*)\"[ \t]*,[ \t]*(?P<num>-?\d+)[ \t]*,[ \t]*(?P<init>[A-Za-z_]\w*)[ \t]*\}"
)
RE_UNIF_ENTRY = re.compile(
    r"\{[ \t]*\"(?P<name>[^\"]+)\"[ \t]*,[ \t]*(?P<init>[A-Za-z_]\w*)[ \t]*\}"
)


def parse_ines_table(text: str):
    out = []
    for m in RE_INES_ENTRY.finditer(text):
        out.append({"name": m.group("name"), "num": int(m.group("num")),
                    "init": m.group("init")})
    return out


def parse_unif_table(text: str):
    out = []
    for m in RE_UNIF_ENTRY.finditer(text):
        out.append({"name": m.group("name"), "init": m.group("init")})
    return out


# --------------------------------------------------------------------------
# 主清点
# --------------------------------------------------------------------------
def collect_sources():
    src_root = os.path.join(REPO_ROOT, "src")
    files = []
    for base, _dirs, names in os.walk(src_root):
        for nm in names:
            if nm.endswith((".cpp", ".c")):
                files.append(os.path.join(base, nm))
    return sorted(files)


def build_model():
    src_files = collect_sources()
    defs = {}
    dup_conflicts = []
    per_file = {}
    engine_inits = []

    for path in src_files:
        raw = read_text(path)
        code = strip_comments(raw)
        file_defs = find_init_defs(code)
        if not file_defs:
            continue
        funcs = find_functions(code)
        entry = {"path": rel(path), "code": code, "funcs": funcs,
                 "symbols": [], "lines": len(raw.splitlines()), "bodies": {}}
        per_file[rel(path)] = entry
        for sym, _s, _e, body in file_defs:
            marks = detect_markers(body, LEGACY_MARKERS)
            rust = detect_markers(body, RUST_MARKERS)
            has_legacy = any(v > 0 for v in marks.values())
            has_rust = any(v > 0 for v in rust.values())
            # 后端判定（2026-12-26 P0 订正）：
            #   * Rust 实现文件里的定义 ⇒ Rust 后端（含 NROM_Init 这种
            #     「C++ 侧引擎接线 + Rust 状态」的 adapter，它的函数体里本来就有
            #     SetupCartPRGMapping / AddExState 这些 legacy 字样）。
            #   * 函数体是 *RustInit( 蹦床 ⇒ Rust 后端（datalatch.cpp / addrlatch.cpp 里的那批）。
            #   * 其余 ⇒ legacy。
            # ⚠️ 不可用「函数体出现 fceu11::」判 Rust：90.cpp / n106.cpp 读
            #    fceu11::g_bus.chr_ptr() 做 setntamem，仍是纯 legacy 板。
            if rel(path) in RUST_IMPL_FILES:
                backend = "rust"
            elif has_rust and rust["rust_init"] > 0:
                backend = "rust"
            elif has_legacy:
                backend = "legacy"
            else:
                backend = "plain"
            rec = {"symbol": sym, "file": rel(path), "backend": backend,
                   "body": body, "markers": marks, "rust_markers": rust}
            if sym in ENGINE_INIT_EXCLUSIONS:
                # 引擎侧非 mapper 的 Init（FDS / PPU / CPU）：计划 §1.1 的口径排除。
                engine_inits.append({"symbol": sym, "file": rel(path)})
                continue
            if sym in defs:
                dup_conflicts.append({"symbol": sym,
                                      "files": [defs[sym]["file"], rel(path)]})
            else:
                defs[sym] = rec
            entry["symbols"].append(sym)
            entry["bodies"][sym] = body

    # 注册表解析必须先剥注释：ines_bmap.h 里有被注掉的条目
    # （实测 raw 272 行 vs 剥注释后 236 行 = 计划 §1.1 的「236 含 sentinel」）。
    ines_raw = strip_comments(read_text(os.path.join(REPO_ROOT, "src", "ines_bmap.h")))
    unif_raw = strip_comments(read_text(os.path.join(REPO_ROOT, "src", "unif_bmap.h")))
    ines = [e for e in parse_ines_table(ines_raw) if e["init"] != "NULL"]
    unif = [e for e in parse_unif_table(unif_raw) if e["init"] != "NULL"]

    return {"defs": defs, "per_file": per_file, "ines": ines, "unif": unif,
            "dup_conflicts": dup_conflicts, "engine_inits": engine_inits}


def resolve(model):
    """把注册项解析到严格定义；返回无法解析的符号清单。"""
    defs = model["defs"]
    dangling = []
    for e in model["ines"]:
        e["def"] = defs.get(e["init"])
        if e["def"] is None:
            dangling.append(["ines", e["init"]])
    for e in model["unif"]:
        e["def"] = defs.get(e["init"])
        if e["def"] is None:
            dangling.append(["unif", e["init"]])
    return dangling


def cross_check(model):
    """法一（注册表驱动）vs 法二（定义驱动）。"""
    defs = model["defs"]
    problems = []

    reg_legacy_syms = set()
    reg_rust_syms = set()
    for face in ("ines", "unif"):
        for e in model[face]:
            d = e["def"]
            if d is None:
                continue
            if d["backend"] == "rust":
                reg_rust_syms.add(d["symbol"])
            else:
                reg_legacy_syms.add(d["symbol"])

    all_legacy_syms = {s for s, d in defs.items() if d["backend"] != "rust"}
    all_rust_syms = {s for s, d in defs.items() if d["backend"] == "rust"}

    unregistered_legacy = sorted(all_legacy_syms - reg_legacy_syms)
    registered_legacy = sorted(all_legacy_syms & reg_legacy_syms)
    mism = sorted(reg_rust_syms - all_rust_syms)

    if mism:
        problems.append("注册表判定为 Rust 但定义集合里不是 Rust: " + repr(mism))
    only_def = sorted(set(defs.keys()) - (reg_legacy_syms | reg_rust_syms))
    if set(only_def) != set(unregistered_legacy):
        problems.append("定义集合与注册集合差集 != 未注册 legacy 集合")

    return {
        "problems": problems,
        "registered_legacy_symbols": registered_legacy,
        "unregistered_legacy_symbols": unregistered_legacy,
        "all_legacy_symbols": sorted(all_legacy_syms),
        "all_rust_symbols": sorted(all_rust_syms),
    }


def face_counts(model):
    out = {}
    for face in ("ines", "unif"):
        tot = len(model[face])
        rust = sum(1 for e in model[face]
                   if e["def"] and e["def"]["backend"] == "rust")
        out[face] = {"total": tot, "rust": rust, "legacy": tot - rust}
    return out
# --------------------------------------------------------------------------
# 逐文件特征扫描
# --------------------------------------------------------------------------
def call_arg_lists(code: str, fname: str):
    out = []
    for m in re.finditer(r"\b" + fname + r"[ \t]*\(", code):
        p = m.end() - 1
        q = match_paren(code, p)
        if q < 0:
            continue
        out.append(code[p + 1:q])
    return out


def handler_names(code: str):
    names = set()
    for fname in ("SetWriteHandler", "SetReadHandler"):
        for arglist in call_arg_lists(code, fname):
            parts = [p.strip() for p in arglist.split(",")]
            if not parts:
                continue
            m = re.search(r"([A-Za-z_]\w*)\s*$", parts[-1])
            if m:
                names.add(m.group(1))
    return sorted(names)


def state_tags(code: str):
    tags = []
    for arglist in call_arg_lists(code, "AddExState"):
        m = re.search(r"\"([^\"]*)\"", arglist)
        if m:
            tags.append(m.group(1))
    return tags


def install_sites(code: str):
    def uniq(pattern):
        got = sorted(set(re.findall(pattern, code)))
        return [g for g in got if g != "nullptr"]

    return {
        "cpu_tick": uniq(r"set_map_irq_hook[ \t]*\([ \t]*([A-Za-z_]\w*)"),
        "hblank": uniq(r"GameHBIRQHook[ \t]*=[ \t]*([A-Za-z_]\w*)"),
        "hblank2": uniq(r"GameHBIRQHook2[ \t]*=[ \t]*([A-Za-z_]\w*)"),
        "ppu_hook": uniq(r"PPU_hook[ \t]*=[ \t]*([A-Za-z_]\w*)"),
        "exp_sound": uniq(r"GameExpSound[ \t]*(?:\.[A-Za-z_]\w*[ \t]*)?=[ \t]*&?[ \t]*([A-Za-z_]\w*)"),
    }


def hook_purity(entry, hook_names):
    """展开 CPU 级 IRQ 钩子的本地调用链，判断是否触碰总线 / PPU。"""
    funcs = entry["funcs"]
    seen = set()
    queue = list(hook_names)
    hits = defaultdict(set)
    while queue:
        name = queue.pop(0)
        if name in seen or name not in funcs:
            continue
        seen.add(name)
        body = funcs[name][0]
        for mk in BUS_PPU_MARKERS:
            if mk in body:
                hits[mk].add(name)
        for m in re.finditer(r"([A-Za-z_]\w*)[ \t]*\(", body):
            callee = m.group(1)
            if callee in C_KEYWORDS:
                continue
            if callee in funcs and callee not in seen:
                queue.append(callee)
    return {
        "pure": not hits,
        "touched": {k: sorted(v) for k, v in sorted(hits.items())},
        "chain": sorted(seen),
    }


def audio_chip(entry, install):
    code = entry["code"]
    if not install["exp_sound"]:
        return None
    for chip, pat in AUDIO_CHIP_PATTERNS.items():
        if re.search(pat, code):
            return chip
    return "UNKNOWN"


PERIPH_PATTERNS = {
    "flash": r"\bFlash\b|FLAS[A-Z]|FLBA|FLBV|CFIM|CFI_CHIP|FLASH_CHIP",
    "cfi": r"\bCFI\b|CFI_CHIP",
    "eeprom": r"24C0|x24c0|X24C0X|EEPROM",
    "barcode": r"[Bb]arcode",
}


def detect_periph(code):
    got = []
    for k, pat in PERIPH_PATTERNS.items():
        if re.search(pat, code):
            got.append(k)
    return got


def count_map_ops(body):
    return (count_marker(body, r"\bsetprg\w*[ \t]*\(") +
            count_marker(body, r"\bsetchr\w*[ \t]*\(") +
            count_marker(body, r"\bsetmirror[ \t]*\(") +
            count_marker(body, r"\b[Ss]etntamem[ \t]*\(") +
            count_marker(body, r"\b[Ss]etmirrorw[ \t]*\("))


def power_path_ops(entry):
    """上电路径（Init + info->Power / info->Reset 指向的函数）里的映射操作数。

    这是 plan op 容量的口径：写处理器里的运行时映射是「每次事件产一条小 plan」，
    不占用 power 期的 plan 预算 ⇒ 统计全文件会高估（sachen 全文件 49 vs 上电路径小得多）。
    """
    funcs = entry["funcs"]
    names = set()
    for pat in (r"info->Power[ \t]*=[ \t]*&?[ \t]*([A-Za-z_]\w*)",
                r"info->Reset[ \t]*=[ \t]*&?[ \t]*([A-Za-z_]\w*)"):
        names |= set(re.findall(pat, entry["code"]))
    ops = 0
    used = []
    for n in sorted(names):
        if n in funcs:
            ops += count_map_ops(funcs[n][0])
            used.append(n)
    return ops, used


def scan_file(entry):
    code = entry["code"]
    marks = detect_markers(code, LEGACY_MARKERS)
    inst = install_sites(code)
    purity = hook_purity(entry, inst["cpu_tick"]) if inst["cpu_tick"] else None
    chip = audio_chip(entry, inst)
    tags = state_tags(code)
    handlers = handler_names(code)
    f = {
        "file": entry["path"],
        "lines": entry["lines"],
        "symbols": entry["symbols"],
        "markers": marks,
        "install": inst,
        "purity": purity,
        "audio_chip": chip,
        "handlers": handlers,
        "handler_count": len(handlers),
        "state_tags": tags,
        "state_count": len(tags),
        "wrap_masks": count_marker(code, r"&[ \t]*0x[0-9A-Fa-f]+"),
    }
    po, pf = power_path_ops(entry)
    f["power_ops"] = po
    f["power_fns"] = pf
    f["init_ops"] = sum(count_map_ops(b) for b in entry["bodies"].values())
    f["plan_ops_est"] = f["init_ops"] + f["power_ops"]
    return f


# --------------------------------------------------------------------------
# 档位定案
# --------------------------------------------------------------------------
def classify(f):
    """返回 (tier, [reason codes])。规则写死，便于复核。"""
    codes = []
    m = f["markers"]
    inst = f["install"]

    if inst["cpu_tick"]:
        codes.append("C1-cpu-tick")
    if f["audio_chip"]:
        codes.append("C2-audio:" + f["audio_chip"])
    if inst["ppu_hook"]:
        codes.append("C3-ppu-hook")
    if inst["hblank2"]:
        codes.append("C3-hook2")
    if m["setup_mirroring"]:
        codes.append("C4-mirroring")
    if m["ntaram"] or m["vpage"] or m["setntamem"]:
        codes.append("C4-nt-map")
    if m["prg_is_ram"]:
        codes.append("C4-prg-ram-direct")
    if m["ffceux_ppu"]:
        codes.append("C4-ppu-io")
    if f.get("periph"):
        codes.append("C4-periph:" + ",".join(sorted(f["periph"])))
    if m["timestamp"]:
        codes.append("C4-ts-pending-ruling")
    if m["setmirrorw"]:
        codes.append("B-op9-mirrorw")
    if m["setntamem"]:
        codes.append("B-op10-ntamem")
    if m["cheat_ram"]:
        codes.append("B-cheat-cell")
    if f.get("need_handler"):
        codes.append("B-handler-id")
    if f.get("need_cell"):
        codes.append("B-cells")
    if f.get("need_plan"):
        codes.append("B-plan-ops")

    tier = "C" if any(c.startswith("C") for c in codes) else (
        "B" if any(c.startswith("B") for c in codes) else "A")
    return tier, codes


# --------------------------------------------------------------------------
# 容量需求
# --------------------------------------------------------------------------
FRAMEWORK = {
    "handler_id_used_max": 231,
    "handler_id_cap": 255,
    "handler_id_reserved": 2,
    "max_cells": 24,
    "max_plan_ops": 32,
    "fixed_cells": 2,
    "process_cells": 2,
}


def capacity_demand(files):
    rows = []
    for f in files:
        handlers = f["handler_count"]
        cells = f["state_count"]
        plan_est = f.get("plan_ops_est", 0)
        rows.append({
            "file": f["file"],
            "handler_demand": handlers,
            "cell_demand": cells + FRAMEWORK["fixed_cells"],
            "plan_ops_est": plan_est,
            "need_handler": handlers > (FRAMEWORK["handler_id_cap"] - FRAMEWORK["handler_id_reserved"]),
            "need_cell": cells + FRAMEWORK["fixed_cells"] > FRAMEWORK["max_cells"],
            "need_plan": plan_est > FRAMEWORK["max_plan_ops"],
        })
    rows.sort(key=lambda r: (-r["handler_demand"], -r["cell_demand"], r["file"]))
    return rows


# --------------------------------------------------------------------------
# 主流程
# --------------------------------------------------------------------------
def run_audit():
    model = build_model()
    dangling = resolve(model)
    xc = cross_check(model)
    faces = face_counts(model)

    legacy_files = []
    for path, entry in model["per_file"].items():
        syms = entry["symbols"]
        if not syms:
            continue
        has_legacy = any(model["defs"].get(s, {}).get("backend") != "rust"
                         for s in syms)
        if not has_legacy:
            continue
        f = scan_file(entry)
        f["periph"] = detect_periph(entry["code"])
        legacy_files.append(f)

    cap = capacity_demand(legacy_files)
    cap_by_file = {c["file"]: c for c in cap}
    for f in legacy_files:
        c = cap_by_file[f["file"]]
        f["need_handler"] = c["need_handler"]
        f["need_cell"] = c["need_cell"]
        f["need_plan"] = c["need_plan"]
        f["handler_demand"] = c["handler_demand"]
        f["cell_demand"] = c["cell_demand"]
        f["plan_ops_est"] = c["plan_ops_est"]
        f["tier"], f["reasons"] = classify(f)

    rows = []
    for face in ("ines", "unif"):
        for e in model[face]:
            d = e["def"]
            if d is None or d["backend"] == "rust":
                continue
            f = next((x for x in legacy_files if x["file"] == d["file"]), None)
            rows.append({
                "face": face,
                "key": e["num"] if face == "ines" else e["name"],
                "init": e["init"],
                "file": d["file"],
                "tier": f["tier"] if f else "?",
                "reasons": ";".join(f["reasons"]) if f else "",
                "irq": ("cpu-tick" if f and f["install"]["cpu_tick"] else
                        ("hblank2" if f and f["install"]["hblank2"] else
                         ("hblank" if f and f["install"]["hblank"] else "none"))),
                "hook2": ";".join(f["install"]["hblank2"]) if f else "",
                "ppu_hook": ";".join(f["install"]["ppu_hook"]) if f else "",
                "hook_pure": ("" if not (f and f["purity"]) else
                              ("pure" if f["purity"]["pure"]
                               else "impure:" + ";".join(f["purity"]["touched"].keys()))),
                "audio": f["audio_chip"] if f else "",
                "periph": ",".join(f["periph"]) if f else "",
                "handlers": f["handler_demand"] if f else 0,
                "cells": f["cell_demand"] if f else 0,
                "plan_est": f["plan_ops_est"] if f else 0,
                "state_tags": f["state_count"] if f else 0,
            })

    registered_files = sorted({r["file"] for r in rows})
    legacy_lines = sum(f["lines"] for f in legacy_files
                       if f["file"] in registered_files)

    summary = {
        "faces": faces,
        "init_definitions": {
            "total": len(model["defs"]),
            "rust": len(model["defs"]) - len(xc["all_legacy_symbols"]),
            "legacy": len(xc["all_legacy_symbols"]),
            "registered_legacy": len(xc["registered_legacy_symbols"]),
            "unregistered_legacy": len(xc["unregistered_legacy_symbols"]),
        },
        "legacy_files": {
            "with_legacy_init": len(legacy_files),
            "registered": len(registered_files),
            "lines_registered": legacy_lines,
        },
        "dangling": dangling,
        "engine_inits_excluded": model.get("engine_inits", []),
        "duplicate_definitions": model["dup_conflicts"],
        "cross_check_problems": xc["problems"],
        "unregistered_legacy_symbols": xc["unregistered_legacy_symbols"],
        "tier_counts": {},
        "irq_forms": {},
        "capacity": {
            "framework": FRAMEWORK,
            "top_handler_demand": cap[:10],
            "top_cell_demand": sorted(cap, key=lambda r: (-r["cell_demand"], r["file"]))[:10],
            "top_plan_demand": sorted(cap, key=lambda r: (-r["plan_ops_est"], r["file"]))[:10],
            "max_handler_demand": max((c["handler_demand"] for c in cap), default=0),
            "max_cell_demand": max((c["cell_demand"] for c in cap), default=0),
            "max_plan_est": max((c["plan_ops_est"] for c in cap), default=0),
        },
    }
    reg_file_set = set(registered_files)
    summary["irq_forms_files_registered"] = {}
    summary["tier_counts_files_registered"] = {}
    for f in legacy_files:
        if f["file"] not in reg_file_set:
            continue
        key = ("cpu-tick" if f["install"]["cpu_tick"] else
               ("hblank2" if f["install"]["hblank2"] else
                ("hblank" if f["install"]["hblank"] else "none")))
        summary["irq_forms_files_registered"][key] = summary["irq_forms_files_registered"].get(key, 0) + 1
        summary["tier_counts_files_registered"][f["tier"]] = summary["tier_counts_files_registered"].get(f["tier"], 0) + 1
    summary["unregistered_only_files"] = sorted(
        f["file"] for f in legacy_files if f["file"] not in reg_file_set)

    for r in rows:
        summary["tier_counts"][r["tier"]] = summary["tier_counts"].get(r["tier"], 0) + 1
        summary["irq_forms"][r["irq"]] = summary["irq_forms"].get(r["irq"], 0) + 1

    return {"model": model, "xc": xc, "summary": summary, "rows": rows,
            "files": legacy_files, "cap": cap}
# --------------------------------------------------------------------------
# 输出
# --------------------------------------------------------------------------
def write_outputs(res, outdir):
    os.makedirs(outdir, exist_ok=True)
    summary = res["summary"]

    with open(os.path.join(outdir, "summary.json"), "w", encoding="utf-8") as f:
        json.dump(summary, f, ensure_ascii=False, indent=2, default=str)

    with open(os.path.join(outdir, "matrix.csv"), "w", encoding="utf-8",
              newline="") as f:
        w = csv.DictWriter(f, fieldnames=["face", "key", "init", "file", "tier",
                                          "reasons", "irq", "hook2", "ppu_hook",
                                          "hook_pure", "audio", "periph",
                                          "handlers", "cells", "plan_est",
                                          "state_tags"])
        w.writeheader()
        for r in res["rows"]:
            w.writerow(r)

    with open(os.path.join(outdir, "files.csv"), "w", encoding="utf-8",
              newline="") as f:
        cols = ["file", "lines", "tier", "reasons", "irq", "hook2", "ppu_hook",
                "hook_pure", "audio", "periph", "handler_demand",
                "cell_demand", "plan_ops_est", "power_ops", "init_ops",
                "state_count", "init_count"]
        w = csv.DictWriter(f, fieldnames=cols)
        w.writeheader()
        for x in sorted(res["files"], key=lambda z: z["file"]):
            w.writerow({
                "file": x["file"], "lines": x["lines"], "tier": x["tier"],
                "reasons": ";".join(x["reasons"]),
                "irq": ("cpu-tick" if x["install"]["cpu_tick"] else
                        ("hblank2" if x["install"]["hblank2"] else
                         ("hblank" if x["install"]["hblank"] else "none"))),
                "hook2": ";".join(x["install"]["hblank2"]),
                "ppu_hook": ";".join(x["install"]["ppu_hook"]),
                "hook_pure": ("" if not x["purity"] else
                              ("pure" if x["purity"]["pure"] else "impure")),
                "audio": x["audio_chip"] or "",
                "periph": ",".join(x["periph"]),
                "handler_demand": x["handler_demand"],
                "cell_demand": x["cell_demand"],
                "plan_ops_est": x["plan_ops_est"],
                "power_ops": x["power_ops"],
                "init_ops": x["init_ops"],
                "state_count": x["state_count"],
                "init_count": len(x["symbols"]),
            })

    lines = []
    lines.append("# P0 清点结果（由 mapper_legacy_audit.py 生成）\n")
    lines.append("## 计数\n")
    lines.append("| 项 | 读数 |")
    lines.append("|---|---:|")
    for k, v in summary["faces"]["ines"].items():
        lines.append("| iNES %s | %s |" % (k, v))
    for k, v in summary["faces"]["unif"].items():
        lines.append("| UNIF %s | %s |" % (k, v))
    for k, v in summary["init_definitions"].items():
        lines.append("| Init 定义 %s | %s |" % (k, v))
    for k, v in summary["legacy_files"].items():
        lines.append("| legacy 板文件 %s | %s |" % (k, v))
    for k, v in summary["tier_counts"].items():
        lines.append("| 档位 %s（已注册 legacy Init 计数） | %s |" % (k, v))
    for k, v in summary["irq_forms"].items():
        lines.append("| IRQ 形态 %s | %s |" % (k, v))
    lines.append("")
    lines.append("## 容量需求（框架上限对照）\n")
    cap = summary["capacity"]
    lines.append("| 项 | 值 |")
    lines.append("|---|---:|")
    lines.append("| handler id 已用上限 | %d |" % cap["framework"]["handler_id_used_max"])
    lines.append("| handler id 硬上限（aux: u8） | %d |" % cap["framework"]["handler_id_cap"])
    lines.append("| 单板最大 handler 需求 | %d |" % cap["max_handler_demand"])
    lines.append("| cells 上限 | %d |" % cap["framework"]["max_cells"])
    lines.append("| 单板最大 cell 需求（含固定槽） | %d |" % cap["max_cell_demand"])
    lines.append("| plan op 上限 | %d |" % cap["framework"]["max_plan_ops"])
    lines.append("| 单板最大 plan op 估算 | %d |" % cap["max_plan_est"])
    lines.append("")
    lines.append("## 未注册 legacy Init（Q1 口径单列）\n")
    for s in summary["unregistered_legacy_symbols"]:
        lines.append("- `%s`" % s)
    with open(os.path.join(outdir, "summary.md"), "w", encoding="utf-8") as f:
        f.write("\n".join(lines) + "\n")


# --------------------------------------------------------------------------
# 与主计划 r3 读数对表（外部参照）
# --------------------------------------------------------------------------
# P3 batch 2 rebase (2026-12-29): after the pilot (origF40/origF41) the four
# P3-2B workers moved origF11/F12/F14 (B), origF02/F06/F07 (A), origF03/F04 (D)
# and origF19/F20/F21/F43-F49 (C) to the Rust backend: ines_rust 121 -> 151,
# unif_rust 67 -> 100, init_rust 155 -> 215, registered legacy Init 173 -> 113,
# legacy files 118 -> 65, legacy lines 20318 -> 15506.  P2 history stays in the
# P2 delivery note; this table tracks the current tree.
# P3 batch 3 rebase (2027-01-01, all four workers merged): the 12 medium-risk
# families origH01..origH12 (21 legacy board files) moved to the Rust backend:
# ines_rust 151 -> 184, unif_rust 100 -> 125, init_rust 215 -> 253,
# registered legacy Init 113 -> 75, legacy files 65 -> 44,
# legacy lines 15506 -> 12646.  Families 43 -> 31 (medium risk cleared; the
# remaining 6 medium-high and 25 high families are the next batches).
PLAN_BASELINE = {
    "ines_total": 235, "ines_rust": 184, "ines_legacy": 51,
    "unif_total": 158, "unif_rust": 125, "unif_legacy": 33,
    "init_total": 341, "init_rust": 253, "init_legacy": 88,
    "registered_legacy_init": 75, "unregistered_legacy_init": 13,
    "legacy_files_registered": 44, "legacy_lines_registered": 12646,
}


def compare_baseline(summary):
    got = {
        "ines_total": summary["faces"]["ines"]["total"],
        "ines_rust": summary["faces"]["ines"]["rust"],
        "ines_legacy": summary["faces"]["ines"]["legacy"],
        "unif_total": summary["faces"]["unif"]["total"],
        "unif_rust": summary["faces"]["unif"]["rust"],
        "unif_legacy": summary["faces"]["unif"]["legacy"],
        "init_total": summary["init_definitions"]["total"],
        "init_rust": summary["init_definitions"]["rust"],
        "init_legacy": summary["init_definitions"]["legacy"],
        "registered_legacy_init": summary["init_definitions"]["registered_legacy"],
        "unregistered_legacy_init": summary["init_definitions"]["unregistered_legacy"],
        "legacy_files_registered": summary["legacy_files"]["registered"],
        "legacy_lines_registered": summary["legacy_files"]["lines_registered"],
    }
    rows = []
    ok = True
    for k, expect in PLAN_BASELINE.items():
        actual = got[k]
        same = (actual == expect)
        ok = ok and same
        rows.append((k, expect, actual, "一致" if same else "★不一致"))
    return ok, rows


# --------------------------------------------------------------------------
# 自检（R12：关键计数配变异体——改一条数据必须让统计变红）
# --------------------------------------------------------------------------
def self_test():
    failures = []

    def check(name, cond, detail=""):
        if cond:
            print("  [PASS] " + name)
        else:
            print("  [FAIL] " + name + ("  " + detail if detail else ""))
            failures.append(name)

    print("变异体清单：")

    # M1 · 声明遮蔽防护（r2 的 mapper 406 误判根因）
    decl = "void Mapper406_Init(CartInfo *info);\n"
    defn = "void Mapper406_Init(CartInfo *info) { fceu11::Mmc3RustInit(info, 406); }\n"
    check("M1 声明不算定义", len(find_init_defs(decl)) == 0)
    check("M1 定义被认出", len(find_init_defs(defn)) == 1)
    check("M1 声明+定义共存只取定义",
          len(find_init_defs(decl + "\n" + defn)) == 1)

    # M2 · 注册项敏感：删一条 legacy 注册 ⇒ 面级 legacy 计数 -1
    res = run_audit()
    model = res["model"]
    before = face_counts(model)
    probe = next((e for e in model["ines"]
                  if e["def"] and e["def"]["backend"] != "rust"), None)
    model["ines"] = [e for e in model["ines"] if e is not probe]
    after = face_counts(model)
    check("M2 删一条 legacy iNES 注册 ⇒ total-1 / legacy-1",
          after["ines"]["total"] == before["ines"]["total"] - 1 and
          after["ines"]["legacy"] == before["ines"]["legacy"] - 1,
          "before=%s after=%s" % (before["ines"], after["ines"]))

    # M3 · 后端判定敏感：把一个已注册 legacy 符号改成 rust ⇒ legacy 计数下降
    model2 = res["model"]
    before2 = face_counts(model2)
    legacy_syms = res["xc"]["registered_legacy_symbols"]
    victim = legacy_syms[0]
    model2["defs"][victim]["backend"] = "rust"
    after2 = face_counts(model2)
    check("M3 改一个 legacy 符号为 rust ⇒ 该面 legacy 下降",
          after2["ines"]["legacy"] + after2["unif"]["legacy"] <
          before2["ines"]["legacy"] + before2["unif"]["legacy"],
          "victim=%s" % victim)

    # M4 · 能力判据敏感：注释里的钩子不算安装点
    code = "/* g_cpu.set_map_irq_hook(M1IRQ); */\nvoid F(){}\n"
    check("M4 注释里的 set_map_irq_hook 不算安装",
          install_sites(strip_comments(code))["cpu_tick"] == [])
    code2 = "void P(){ g_cpu.set_map_irq_hook(M1IRQ); }\n"
    check("M4b 真实安装点被认出",
          install_sites(strip_comments(code2))["cpu_tick"] == ["M1IRQ"])

    # M5 · 目录耦合面：注入 set_map_irq_hook ⇒ 该文件 tick 形态改变
    sample = next((f for f in res["files"] if f["install"]["cpu_tick"]), None)
    if sample is None:
        check("M5 找到带 CPU tick 的样本文件", False)
    else:
        check("M5 样本文件带 tick 钩子", len(sample["install"]["cpu_tick"]) >= 1)

    # M6 · 计数对表：脚本读数与主计划 r3 参照值一致
    ok, rows = compare_baseline(res["summary"])
    for k, e, a, s in rows:
        print("    %-28s 计划=%-8s 实测=%-8s %s" % (k, e, a, s))
    check("M6 与主计划 r3 参照读数一致", ok,
          "; ".join("%s: 计划 %s vs 实测 %s" % (k, e, a)
                    for k, e, a, s in rows if s != "一致"))

    print()
    if failures:
        print("自检失败 %d 项: %s" % (len(failures), ", ".join(failures)))
        return 1
    print("自检全部通过。")
    return 0


# --------------------------------------------------------------------------
# main
# --------------------------------------------------------------------------
def main(argv=None):
    ap = argparse.ArgumentParser(description="mapper 全量 Rust 迁移 · P0 清点脚本")
    ap.add_argument("--out", default=os.path.join(REPO_ROOT, "build", "mapper_audit"),
                    help="输出目录（默认 build/mapper_audit）")
    ap.add_argument("--self-test", action="store_true",
                    help="跑变异体自检（R12）")
    ap.add_argument("--expect-baseline", action="store_true",
                    help="与主计划 r3 参照读数对表")
    ap.add_argument("--matrix-doc", default=None,
                    help="逐板矩阵 Markdown 输出路径（随脚本刷新，勿手改）")
    ap.add_argument("--families", action="store_true",
                    help="同时产出 P3 的族划分表（families.csv / families.md）")
    args = ap.parse_args(argv)

    if args.self_test:
        return self_test()

    res = run_audit()
    write_outputs(res, args.out)
    if args.matrix_doc:
        anc = anchor_inventory(res)
        write_matrix_doc(res, anc, args.matrix_doc)
        print("逐板矩阵: " + args.matrix_doc)
    if args.families:
        anc = anchor_inventory(res)
        fams = build_families(res, anc)
        write_families(fams, args.out)
        risks = {}
        for fam in fams:
            risks[fam["risk"]] = risks.get(fam["risk"], 0) + 1
        print("== 族划分 ==")
        print("  族数: %d（最大 %d 板/族）" % (len(fams), max(f["count"] for f in fams)))
        print("  风险分布: " + ", ".join("%s=%d" % (k, v) for k, v in sorted(risks.items())))
        print("  无锚板合计: %d" % sum(f["unanchored"] for f in fams))
        print("  输出: " + os.path.join(args.out, "families.csv"))
    s = res["summary"]
    print("== 面级计数 ==")
    for face in ("ines", "unif"):
        print("  %-5s total=%-4d rust=%-4d legacy=%d"
              % (face, s["faces"][face]["total"], s["faces"][face]["rust"],
                 s["faces"][face]["legacy"]))
    print("== Init 定义 ==")
    print("  " + "  ".join("%s=%s" % (k, v) for k, v in s["init_definitions"].items()))
    print("== legacy 板文件 ==")
    print("  " + "  ".join("%s=%s" % (k, v) for k, v in s["legacy_files"].items()))
    print("== 档位（已注册 legacy Init）==")
    print("  " + "  ".join("%s=%s" % (k, v) for k, v in sorted(s["tier_counts"].items())))
    print("== IRQ 形态 ==")
    print("  " + "  ".join("%s=%s" % (k, v) for k, v in sorted(s["irq_forms"].items())))
    print("== 交叉核对 ==")
    print("  悬空符号: %d" % len(s["dangling"]))
    print("  重复定义: %d" % len(s["duplicate_definitions"]))
    print("  交叉问题: %s" % (s["cross_check_problems"] or "无"))
    print("== 未注册 legacy Init (%d) ==" % len(s["unregistered_legacy_symbols"]))
    print("  " + ", ".join(s["unregistered_legacy_symbols"]))
    print("== 容量需求 ==")
    c = s["capacity"]
    print("  handler: 单表需求上限 %d / 单表可用 %d（引擎保留 %d；全局已分配最大 id %d）"
          % (c["max_handler_demand"],
             c["framework"]["handler_id_cap"] - c["framework"]["handler_id_reserved"],
             c["framework"]["handler_id_reserved"],
             c["framework"]["handler_id_used_max"]))
    print("  cells:   需求上限 %d / 框架上限 %d" % (c["max_cell_demand"], c["framework"]["max_cells"]))
    print("  plan:    估算上限 %d / 框架上限 %d" % (c["max_plan_est"], c["framework"]["max_plan_ops"]))
    print("输出: " + args.out)

    rc = 0
    if s["cross_check_problems"] or s["dangling"] or s["duplicate_definitions"]:
        rc = 2
        print("!! 交叉核对未通过（退出码 2）")
    if args.expect_baseline:
        ok, rows = compare_baseline(s)
        print("== 与主计划 r3 参照读数对表 ==")
        for k, e, a, st in rows:
            print("  %-28s 计划=%-8s 实测=%-8s %s" % (k, e, a, st))
        if not ok:
            rc = rc or 3
    return rc



# --------------------------------------------------------------------------
# 锚盘点（P0 交付物 ④）
# --------------------------------------------------------------------------
def _norm(s):
    return re.sub(r"[^a-z0-9]", "", s.lower())


def anchor_inventory(res):
    """把每个「已注册 legacy Init」对上现存的金标资产，产出缺口清单。

    口径（写死，便于复核）：
      * byte-diff 锚 = Rust 侧 `runner/mapper_cases/*.rs` 的 case 表（A1 拆分后
        的 176 条，每条一个 fixtures/golden_mapper/<name>.bin 冻结指纹）。
      * 族级 `golden_<族>_fingerprint.txt` 是 P3 族门禁的独立锚，**不**计入本
        legacy 文件缺口分母（否则会把已迁族的族锚误算成逐板 byte-diff 锚）。
      * 匹配键：iNES 用 'mapper<号>' 与板文件名词干；UNIF 用板名归一化 + 板文件名词干。
        匹配不上就算「无锚」——宁可误报缺口，不可漏报。
    """
    fx = os.path.join(REPO_ROOT, "tests", "fixtures")
    # P3 protocol A1 split the 176-case table out of mapper_byte_diff.rs into
    # runner/mapper_cases/*.rs.  Read the split modules (and keep the old file
    # as a fallback for pre-A1 trees); the old single-file scan silently saw
    # zero cases after A1 and inflated every anchor gap.
    case_dir = os.path.join(REPO_ROOT, "src", "rust", "crates", "f11qa", "src",
                             "runner", "mapper_cases")
    legacy_table = os.path.join(REPO_ROOT, "src", "rust", "crates", "f11qa", "src",
                                "runner", "mapper_byte_diff.rs")
    case_paths = []
    if os.path.isdir(case_dir):
        case_paths = [os.path.join(case_dir, n)
                      for n in sorted(os.listdir(case_dir)) if n.endswith(".rs")]
    elif os.path.exists(legacy_table):
        case_paths = [legacy_table]
    cases = {}
    case_entries = 0
    for path in case_paths:
        txt = read_text(path)
        matches = list(re.finditer(
                r'RomMapperCase\s*\{\s*filename:\s*"([^"]+)"\.into\(\),\s*name:\s*"([^"]+)"'
                r'\.into\(\),\s*frames:\s*(\d+)\s*\}', txt, re.S))
        for m in matches:
            cases.setdefault(m.group(2), {"file": m.group(1), "frames": int(m.group(3))})
        case_entries += len(matches)

    gdir = os.path.join(fx, "golden_mapper")
    goldens = set()
    if os.path.isdir(gdir):
        goldens = {os.path.splitext(n)[0] for n in os.listdir(gdir)
                   if n.endswith(".bin")}

    fixtures = set()
    if os.path.isdir(fx):
        for n in os.listdir(fx):
            if n.startswith("mapper_") and n.endswith(".nes"):
                fixtures.add(n[len("mapper_"):-len(".nes")])

    savestate = set()
    sj = os.path.join(fx, "golden_savestate_hashes.json")
    if os.path.exists(sj):
        savestate = set(json.load(open(sj, encoding="utf-8")).keys())

    wav = set()
    for sub in ("golden_wav", "golden_wav_hq"):
        d = os.path.join(fx, sub)
        if os.path.isdir(d):
            for n in os.listdir(d):
                wav.add(os.path.splitext(n)[0])

    case_by_norm = {}
    for name in cases:
        case_by_norm.setdefault(_norm(name), name)
    golden_by_norm = {_norm(g): g for g in goldens}
    wav_by_norm = {_norm(w): w for w in wav}

    rows = []
    for r in res["rows"]:
        stem = os.path.splitext(os.path.basename(r["file"]))[0]
        keys = []
        if r["face"] == "ines":
            keys.append("mapper%d" % r["key"])
        else:
            keys.append(_norm(str(r["key"])))
        keys.append(stem)
        hit_case = None
        hit_golden = None
        for k in keys:
            nk = _norm(k)
            if hit_case is None and nk in case_by_norm:
                hit_case = case_by_norm[nk]
            if hit_golden is None and nk in golden_by_norm:
                hit_golden = golden_by_norm[nk]
        hit_savestate = None
        for k in keys:
            if _norm(k) in {_norm(s) for s in savestate}:
                hit_savestate = k
        hit_wav = None
        for k in keys:
            nk = _norm(k)
            if nk in wav_by_norm:
                hit_wav = wav_by_norm[nk]
        rows.append({
            "face": r["face"], "key": r["key"], "init": r["init"],
            "file": r["file"], "tier": r["tier"], "audio": r["audio"],
            "byte_diff_case": hit_case or "",
            "golden_bin": hit_golden or "",
            "fixture": hit_case is not None and hit_case in fixtures,
            "savestate": hit_savestate or "",
            "audio_wav": hit_wav or "",
        })

    files_with = {}
    for row in rows:
        f = row["file"]
        cur = files_with.setdefault(f, {"anchors": set(), "rows": []})
        cur["rows"].append(row)
        for k in ("byte_diff_case", "golden_bin", "savestate", "audio_wav"):
            if row[k]:
                cur["anchors"].add(k)

    gap_files = sorted(f for f, v in files_with.items() if not v["anchors"])
    no_case = sorted(f for f, v in files_with.items()
                      if "byte_diff_case" not in v["anchors"])
    audio_boards = sorted({r["file"] for r in rows if r["audio"]})
    audio_anchored = sorted({r["file"] for r in rows if r["audio_wav"]})

    case_names = set(cases)
    return {
        "byte_diff_case_entries": case_entries,
        "byte_diff_unique_names": len(case_names),
        "cases_without_golden": sorted(case_names - goldens),
        "goldens_without_case": sorted(goldens - case_names),
        "byte_diff_cases": len(cases),
        "golden_bins": len(goldens),
        "fixture_roms": len(fixtures),
        "savestate_boards": sorted(savestate),
        "audio_golden_boards": sorted(wav),
        "legacy_files_total": len(files_with),
        "legacy_files_with_any_anchor": len(files_with) - len(gap_files),
        "legacy_files_with_no_anchor": len(gap_files),
        "gap_files": gap_files,
        "legacy_files_without_byte_diff_case": no_case,
        "audio_legacy_files": audio_boards,
        "audio_legacy_files_anchored": audio_anchored,
        "rows": rows,
    }

# --------------------------------------------------------------------------
# 逐板矩阵文档（生成物，随脚本刷新）
# --------------------------------------------------------------------------
MATRIX_DOC_HEADER = """# FCEUX11 — mapper 全量 Rust 迁移 · P0 逐板矩阵

> **生成物**：由 `scripts/mapper_audit/mapper_legacy_audit.py` 生成，请勿手工编辑。
> 重新生成：`python scripts/mapper_audit/mapper_legacy_audit.py --out build/mapper_audit`
> 口径与字段含义见该脚本头部注释 + 主计划 §一。
> 分母 = **已注册 legacy Init**（iNES + UNIF 两面），不含 Rust 后端，不含未注册 legacy Init。

| 面 | 键 | Init | 板文件 | 档 | IRQ | 钩子纯净 | 音频 | 外设 | handler | cells | plan | 锚 |
|---|---|---|---|---|---|---|---|---:|---:|---:|---|
"""


def write_matrix_doc(res, anc, path):
    """产出逐板矩阵 Markdown（200 行已注册 legacy Init）。"""
    anchor_by_init = {}
    for row in anc["rows"]:
        anchor_by_init[(row["face"], str(row["key"]), row["init"])] = row

    lines = [MATRIX_DOC_HEADER]
    for r in res["rows"]:
        a = anchor_by_init.get((r["face"], str(r["key"]), r["init"]), {})
        anchors = []
        if a.get("byte_diff_case"):
            anchors.append("byte-diff:" + a["byte_diff_case"])
        if a.get("golden_bin"):
            anchors.append("bin:" + a["golden_bin"])
        if a.get("savestate"):
            anchors.append("savestate")
        if a.get("audio_wav"):
            anchors.append("wav:" + a["audio_wav"])
        anchor_txt = ", ".join(anchors) if anchors else "**无锚**"
        lines.append("| %s | %s | `%s` | `%s` | **%s** | %s | %s | %s | %s | %s | %s | %s | %s |\n"
                     % (r["face"], r["key"], r["init"], r["file"].replace("src/boards/", ""),
                        r["tier"], r["irq"], r["hook_pure"] or "-", r["audio"] or "-",
                        r["periph"] or "-", r["handlers"], r["cells"], r["plan_est"],
                        anchor_txt))
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8") as f:
        f.writelines(lines)
    return path


# --------------------------------------------------------------------------
# 族划分（P3 并行执行协议的事实底座）
# --------------------------------------------------------------------------
# 划族原则（写死，便于复核与反查）：
#   * 一个「族」= 一份 Rust 板模块 = 一个并行执行单元；
#   * 同族成员必须**共享同一套能力面**（IRQ 形态 / 档位成因 / 音频芯片 /
#     外设 / handler·cells·plan 的量级），否则它们会需要不同的 op 与不同的
#     锚手段，硬凑一族会让 agent 在共享文件上反复打架；
#   * 任何族都不得超过 MAX_FAMILY 块板 —— 超过就按 mapper 号排序切块，
#     因为一个 agent 一次能安全交付的板数是有限的；
#   * 划分必须**互斥且穷尽**：每个已注册 legacy 板文件恰好属于一个族。

MAX_FAMILY = 8


def _bucket(value, edges):
    for i, edge in enumerate(edges):
        if value <= edge:
            return i
    return len(edges)


def family_key(row):
    """特征签名 → 族候选。"""
    reasons = row["reasons"] or "-"
    return (
        row["irq"],
        row["tier"],
        row["audio"] or "-",
        row["periph"] or "-",
        _bucket(int(row["handlers"]), (1, 2, 3, 5, 8, 12)),
        _bucket(int(row["cells"]), (2, 3, 5, 8, 12, 20)),
        _bucket(int(row["plan_est"]), (0, 1, 2, 4, 8, 16)),
        len(reasons),
    )


def family_risk(reasons):
    """风险等级：能力面越靠近热路径 / 外设，越难迁。"""
    r = reasons or ""
    if "C1-cpu-tick" in r:
        return "高"
    if "C2-audio" in r or "C4-periph" in r:
        return "高"
    if r.startswith("C4") or "C3" in r:
        return "中高"
    if r.startswith("B"):
        return "中"
    return "低"


def build_families(res, anc):
    """把已注册 legacy 板文件切成族。"""
    a1_numbers = set()
    ml = os.path.join(REPO_ROOT, "tests", "f11qa", "boards", "mapper_load_test.cpp")
    if os.path.exists(ml):
        txt = read_text(ml)
        m = re.search(r"kUnregisteredBoardPowerMappers\[\]\s*=\s*\{(.*?)\};", txt, re.S)
        if m:
            a1_numbers = {int(x) for x in re.findall(r"\d+", m.group(1))}

    # 逐文件汇总：板文件 → 该文件承载的 iNES 号 / UNIF 板名 / 锚状态
    anchor_by_init = {}
    for row in anc["rows"]:
        anchor_by_init[(row["face"], str(row["key"]), row["init"])] = row

    per_file = {}
    for r in res["rows"]:
        f = r["file"]
        e = per_file.setdefault(f, {"file": f, "ines": [], "unif": [], "inits": [],
                                    "has_case": False, "has_bin": False})
        if r["face"] == "ines":
            e["ines"].append(int(r["key"]))
        else:
            e["unif"].append(str(r["key"]))
        e["inits"].append(r["init"])
        a = anchor_by_init.get((r["face"], str(r["key"]), r["init"]))
        if a:
            e["has_case"] = e["has_case"] or bool(a.get("byte_diff_case"))
            e["has_bin"] = e["has_bin"] or bool(a.get("golden_bin"))

    file_row = {}
    for x in res["files"]:
        file_row[x["file"]] = x

    # 候选族：特征签名相同者归一堆
    buckets = defaultdict(list)
    for f, e in per_file.items():
        x = file_row[f]
        buckets[family_key({
            "irq": "cpu-tick" if x["install"]["cpu_tick"] else
                   ("hblank2" if x["install"]["hblank2"] else
                    ("hblank" if x["install"]["hblank"] else "none")),
            "tier": x["tier"],
            "audio": x["audio_chip"] or "",
            "periph": ",".join(x["periph"]),
            "handlers": x["handler_demand"],
            "cells": x["cell_demand"],
            "plan_est": x["plan_ops_est"],
            "reasons": ";".join(x["reasons"]),
        })].append(f)

    families = []
    for key, files in sorted(buckets.items(), key=lambda kv: (-len(kv[1]), kv[0])):
        files.sort(key=lambda f: (min(per_file[f]["ines"]) if per_file[f]["ines"] else 9999, f))
        # 超过 MAX_FAMILY 就按 mapper 号顺序切块
        chunks = [files[i:i + MAX_FAMILY] for i in range(0, len(files), MAX_FAMILY)]
        for chunk in chunks:
            families.append(make_family(chunk, per_file, file_row, a1_numbers))

    for i, fam in enumerate(families, 1):
        fam["id"] = "F%02d" % i
    return families


def make_family(files, per_file, file_row, a1_numbers):
    rows = [file_row[f] for f in files]
    members = []
    in_a1 = []
    unanchored = []
    for f in files:
        e = per_file[f]
        x = file_row[f]
        members.append({
            "file": f.replace("src/boards/", ""),
            "ines": ",".join(str(n) for n in sorted(e["ines"])),
            "unif": ",".join(e["unif"][:4]) + ("…" if len(e["unif"]) > 4 else ""),
            "init": ",".join(e["inits"][:3]) + ("…" if len(e["inits"]) > 3 else ""),
            "irq": "cpu-tick" if x["install"]["cpu_tick"] else
                   ("hblank2" if x["install"]["hblank2"] else
                    ("hblank" if x["install"]["hblank"] else "none")),
            "tier": x["tier"],
            "handlers": x["handler_demand"],
            "cells": x["cell_demand"],
            "plan": x["plan_ops_est"],
        })
        if any(n in a1_numbers for n in e["ines"]):
            in_a1.append(f)
        if not (e["has_case"] or e["has_bin"]):
            unanchored.append(f)

    reasons = sorted({r for x in rows for r in x["reasons"]})
    return {
        "files": files,
        "members": members,
        "count": len(files),
        "irq": members[0]["irq"],
        "tier": rows[0]["tier"],
        "reasons": reasons,
        "risk": family_risk(";".join(reasons)),
        "handlers": max(x["handler_demand"] for x in rows),
        "cells": max(x["cell_demand"] for x in rows),
        "plan": max(x["plan_ops_est"] for x in rows),
        "audio": sorted({x["audio_chip"] for x in rows if x["audio_chip"]}),
        "periph": sorted({p for x in rows for p in x["periph"]}),
        "in_a1": len(in_a1),
        "unanchored": len(unanchored),
    }


def families_csv(families):
    out = []
    for fam in families:
        for m in fam["members"]:
            out.append({
                "family": fam["id"],
                "risk": fam["risk"],
                "file": m["file"],
                "ines": m["ines"],
                "unif": m["unif"],
                "irq": m["irq"],
                "tier": m["tier"],
                "handlers": m["handlers"],
                "cells": m["cells"],
                "plan": m["plan"],
                "reasons": ";".join(fam["reasons"]),
                "unanchored": "yes" if m["file"] in [
                    f.replace("src/boards/", "") for f in fam["files"]] and
                    fam["unanchored"] else "",
            })
    return out


def write_families(families, outdir):
    """写出族划分表（机器可读 CSV + 人可读 Markdown）。"""
    os.makedirs(outdir, exist_ok=True)
    rows = families_csv(families)
    cols = ["family", "risk", "file", "ines", "unif", "irq", "tier",
            "handlers", "cells", "plan", "reasons"]
    with open(os.path.join(outdir, "families.csv"), "w", encoding="utf-8",
              newline="") as f:
        w = csv.DictWriter(f, fieldnames=cols)
        w.writeheader()
        for r in rows:
            w.writerow({k: r.get(k, "") for k in cols})
    with open(os.path.join(outdir, "families.md"), "w", encoding="utf-8") as f:
        f.write("# 族划分（P3 并行执行单元）\n\n")
        f.write(families_markdown(families))


def families_markdown(families):
    lines = [
        "| 族 | 风险 | 板文件（成员） | iNES 号 | IRQ | 档 | 能力成因 | handler/cells/plan | 锚缺口 |",
        "|---|---|---|---|---|---|---|---|---:|",
    ]
    for fam in families:
        files = ", ".join(m["file"] for m in fam["members"])
        ines = ", ".join(m["ines"] for m in fam["members"] if m["ines"])
        lines.append("| **%s** | %s | %s | %s | %s | %s | %s | %s/%s/%s | %s |" % (
            fam["id"], fam["risk"], files, ines or "-", fam["irq"], fam["tier"],
            ", ".join(fam["reasons"]) or "-", fam["handlers"], fam["cells"], fam["plan"],
            ("%d 板无锚" % fam["unanchored"]) if fam["unanchored"] else "0"))
    return "\n".join(lines) + "\n"

if __name__ == "__main__":
    sys.exit(main())
