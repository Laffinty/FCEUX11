#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Derive the UNIF board-name -> Rust board-code table from the tree (read-only).

P1-5: the UNIF loader's board table (`src/unif_bmap.h`) names 158 boards.  A
board whose Init is Rust-backed is registered under a *board code* (an iNES
mapper number or a UNIF-only sentinel 300..335).  This script derives
`name -> code` for every UNIF board from the source itself:

  * the name set comes from `src/unif_bmap.h`;
  * Rust vs legacy comes from the P0 audit model (`mapper_legacy_audit.py`);
  * a Rust-backed board's code is the literal / symbolic constant its Init
    trampoline passes to `*RustInit(info, <code>)` (resolved through the
    C++ `constexpr` definitions, including the ones in
    `src/mapper_mmc3_rust.h`).

Legacy (not yet migrated) boards have no Rust board code: -1.

Usage:
    python scripts/mapper_audit/gen_unif_board_codes.py            # print rows
    python scripts/mapper_audit/gen_unif_board_codes.py --check    # drift gate
"""
from __future__ import annotations

import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
REPO_ROOT = os.path.abspath(os.path.join(HERE, "..", ".."))
SRC = os.path.join(REPO_ROOT, "src")
UNIF_RS = os.path.join(REPO_ROOT, "src", "rust", "crates", "fceux11-formats", "src", "unif.rs")

sys.path.insert(0, HERE)
import mapper_legacy_audit as audit  # noqa: E402

LEGACY_CODE = -1


def _walk_src(exts):
    for base, _dirs, names in os.walk(SRC):
        if "rust" in base.split(os.sep):
            continue
        for nm in sorted(names):
            if nm.endswith(exts):
                yield os.path.join(base, nm)


def _const_table():
    """Every C++ integer constant definition: name -> set of raw rhs strings."""
    table = {}
    pat = re.compile(
        r"(?:constexpr|const)\s+(?:uint32_t|unsigned(?:\s+int)?|int|uint32)\s+([A-Za-z_]\w*)\s*=\s*([^;]+);"
    )
    for path in _walk_src((".cpp", ".h")):
        txt = audit.strip_comments(
            open(path, encoding="utf-8", errors="replace").read()
        )
        for m in pat.finditer(txt):
            table.setdefault(m.group(1), set()).add(m.group(2).strip())
    return table


def _resolve_token(tok, consts, depth=0):
    tok = tok.strip()
    if depth > 12:
        return None
    if re.fullmatch(r"\d+", tok):
        return int(tok)
    if tok.startswith("fceu11::"):
        tok = tok[len("fceu11::"):]
    if tok not in consts:
        return None
    vals = set()
    for rhs in consts[tok]:
        v = _resolve_token(rhs, consts, depth + 1)
        if v is None:
            return None
        vals.add(v)
    return next(iter(vals)) if len(vals) == 1 else None


CODE_PAT = re.compile(
    r"(?:Mmc3RustInit|AddrLatchRustInit|LatchRustInit|NromRustInit|\w*RustInit)\s*\(\s*[^,]+,\s*([^)]+)\)"
)


def derive():
    """Return [(name, backend, code)] in unif_bmap.h order."""
    unif_raw = audit.strip_comments(
        open(os.path.join(SRC, "unif_bmap.h"), encoding="utf-8", errors="replace").read()
    )
    unif = audit.parse_unif_table(unif_raw)
    model = audit.build_model()
    audit.resolve(model)
    consts = _const_table()
    # NROM_Init is a hand-written adapter (mapper0_rust.cpp), not a *RustInit
    # trampoline with a numeric board argument: its board code is 0.
    special = {"NROM_Init": 0}
    rows = []
    for e in unif:
        d = model["defs"].get(e["init"])
        if d is None:
            raise SystemExit("UNIF init %s has no definition" % e["init"])
        backend = "rust" if d["backend"] == "rust" else "legacy"
        code = LEGACY_CODE
        if backend == "rust":
            if e["init"] in special:
                code = special[e["init"]]
            else:
                m = CODE_PAT.search(d["body"])
                if not m:
                    raise SystemExit(
                        "Rust UNIF init %s (%s) has no *RustInit code argument"
                        % (e["name"], e["init"])
                    )
                code = _resolve_token(m.group(1), consts)
                if code is None:
                    raise SystemExit(
                        "cannot resolve board code %r for %s (%s)"
                        % (m.group(1).strip(), e["name"], e["init"])
                    )
        rows.append((e["name"], backend, code))
    return rows


# --- the Rust table side ----------------------------------------------------

ENTRY_PAT = re.compile(
    r'name:\s*cstr!\("([^"]+)"\),\s*flags:\s*([^,\n]+),\s*board_code:\s*(-?\d+),'
)


def parse_rust_table():
    text = open(UNIF_RS, encoding="utf-8").read()
    return [(m.group(1), int(m.group(3)), m.group(2).strip()) for m in ENTRY_PAT.finditer(text)]


def main():
    rows = derive()
    if "--check" in sys.argv:
        table = parse_rust_table()
        if len(rows) != len(table):
            print("FAIL: unif_bmap.h has %d names, unif.rs table has %d" % (len(rows), len(table)))
            return 1
        bad = 0
        for (name, _backend, code), (rname, rcode, _flags) in zip(rows, table):
            if name != rname or code != rcode:
                bad += 1
                print("MISMATCH: bmap %s code %d vs unif.rs %s code %d" % (name, code, rname, rcode))
        covered = sum(1 for _, b, _ in rows if b == "rust")
        print("checked %d names, rust-covered %d, mismatches %d" % (len(rows), covered, bad))
        return 1 if bad else 0

    covered = 0
    for name, backend, code in rows:
        if backend == "rust":
            covered += 1
        print("%s\t%s\t%d" % (name, backend, code))
    print("# total %d, rust %d, legacy %d" % (len(rows), covered, len(rows) - covered))
    return 0


if __name__ == "__main__":
    sys.exit(main())
