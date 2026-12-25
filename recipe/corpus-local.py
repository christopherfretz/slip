#!/usr/bin/env python3
"""Copies the configured llvm corpus: python3 -I corpus-local.py SEED DEST

SEED and DEST are corpus roots; the corpus is SEED/llvm, made by `cargo xtask
corpus configure llvm` with SLIP_CORPUS_DIR=SEED. Nothing is compiled.

Copied: the whole checkout but its `.git` (a rename owns all of src/, so its
scan also reads projects the compile database does not name), and from the
build tree every file that is not a build product (generated headers, the
compile database). The path prefix is rewritten in the database, the stamps
and the one generated file that holds paths. Build products and the build
system's own files stay behind, so nothing can be built in the copy by
accident.

It replaces nothing that exists, and every file and directory appears under
its final name only when complete, so an interrupted copy can be resumed.
"""
import json
import os
import shutil
import sys

NOT_COPIED = {".git"}
SKIP_EXT = {".o", ".a", ".so", ".log", ".tmp", ".d", ".cmake", ".make"}
SKIP_NAMES = {"Makefile", "CMakeCache.txt"}
SKIP_TOP = {"bin", "rename-copy", "rename-build", "slip-store"}
REWRITE = {"compile_commands.json", "BuildVariables.inc"}


def main():
    if len(sys.argv) != 3:
        sys.exit("usage: corpus-local.py SEED DEST")
    seed, dest = (os.path.abspath(a) for a in sys.argv[1:])
    s, d = os.path.join(seed, "llvm"), os.path.join(dest, "llvm")

    def rewrite(src, dst):
        with open(src, encoding="utf-8") as f:
            text = f.read().replace(seed, dest)
        with open(dst + ".partial", "w", encoding="utf-8") as f:
            f.write(text)
        os.rename(dst + ".partial", dst)

    os.makedirs(os.path.join(d, "src"), exist_ok=True)
    for t in sorted(os.listdir(os.path.join(s, "src"))):
        frm, to = os.path.join(s, "src", t), os.path.join(d, "src", t)
        if t in NOT_COPIED or os.path.lexists(to):
            continue
        if os.path.lexists(to + ".partial"):  # left by an interrupted run
            if os.path.isdir(to + ".partial") and not os.path.islink(to + ".partial"):
                shutil.rmtree(to + ".partial")
            else:
                os.remove(to + ".partial")
        if os.path.isdir(frm) and not os.path.islink(frm):
            shutil.copytree(frm, to + ".partial", symlinks=True)
        else:
            shutil.copy2(frm, to + ".partial", follow_symlinks=False)
        os.rename(to + ".partial", to)
    copied = 0
    build = os.path.join(s, "build")
    for root, dirs, files in os.walk(build):
        rel = os.path.relpath(root, build)
        parts = rel.split(os.sep)
        if "CMakeFiles" in parts or parts[0] in SKIP_TOP:
            dirs[:] = []
            continue
        # Every directory, even an empty one: database entries `cd` into them.
        os.makedirs(os.path.join(d, "build", rel), exist_ok=True)
        for f in files:
            src = os.path.join(root, f)
            if f in SKIP_NAMES or os.path.splitext(f)[1] in SKIP_EXT or os.path.islink(src):
                continue
            dst = os.path.join(d, "build", rel, f)
            if os.path.exists(dst):
                continue
            if f in REWRITE:
                rewrite(src, dst)
            else:
                shutil.copyfile(src, dst + ".partial")
                os.rename(dst + ".partial", dst)
            copied += 1
    for stamp in ("fetch.stamp", "configure.stamp", "generate.stamp"):
        if not os.path.exists(os.path.join(d, stamp)):
            rewrite(os.path.join(s, stamp), os.path.join(d, stamp))
    print(f"corpus-local: {d}: {copied} build-tree files copied")
    with open(os.path.join(d, "build", "compile_commands.json"), encoding="utf-8") as f:
        db = json.load(f)
    missing = sorted({e["directory"] for e in db if not os.path.isdir(e["directory"])})
    for m in missing[:10]:
        print(f"corpus-local: missing directory of a database entry: {m}", file=sys.stderr)
    if missing:
        print(f"corpus-local: {len(missing)} directories of the database missing", file=sys.stderr)
        return 1
    print(f"corpus-local: every directory of the database's {len(db)} entries exists")
    return 0


if __name__ == "__main__":
    sys.exit(main())
