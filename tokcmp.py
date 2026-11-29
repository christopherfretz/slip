#!/usr/bin/env python3
"""Compare clang-19 token streams (after preprocessing) of the images the
zz_review174d probe writes: root.cc against ref.cc, and every copy image
(w*.cc, include*.cc) against root.cc, under -std=c++20 (no trigraphs) and
-std=c++14 (trigraphs on)."""
import os
import re
import subprocess
import sys
from multiprocessing import Pool

TOK = re.compile(r"^(\S+) '(.*)'\t")


def tokens(path, std):
    p = subprocess.run(
        ["clang++-19", f"-std={std}", "-w", "-ferror-limit=0", "-Xclang", "-dump-tokens",
         "-fsyntax-only", "-x", "c++", path],
        capture_output=True, text=True, errors="replace")
    out = []
    for line in p.stderr.splitlines():
        m = TOK.match(line)
        if m:
            out.append((m.group(1), m.group(2)))
    return out


def one(case_dir):
    res = []
    names = sorted(os.listdir(case_dir))
    if "root.cc" not in names:
        return res
    root = os.path.join(case_dir, "root.cc")
    for std in ("c++20", "c++14"):
        rt = tokens(root, std)
        if "ref.cc" in names:
            ft = tokens(os.path.join(case_dir, "ref.cc"), std)
            if ft != rt:
                res.append((case_dir, "ref", std))
        for n in names:
            if n.startswith("w") or n.startswith("include"):
                wt = tokens(os.path.join(case_dir, n), std)
                if wt != rt:
                    res.append((case_dir, n, std))
    return res


def main():
    base = sys.argv[1]
    dirs = [os.path.join(base, d) for d in sorted(os.listdir(base)) if d.startswith("c")]
    copies = sum(1 for d in dirs for n in os.listdir(d) if n.startswith(("w", "include")))
    with Pool(6) as pool:
        out = [r for rs in pool.map(one, dirs, chunksize=16) for r in rs]
    print(f"cases {len(dirs)}, differing copy images {copies}, token mismatches {len(out)}")
    for r in out[:60]:
        print("MISMATCH", *r)


if __name__ == "__main__":
    main()
