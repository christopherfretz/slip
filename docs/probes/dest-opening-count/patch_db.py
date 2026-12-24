#!/usr/bin/env python3
"""Create a proxy corpus directory with a patched copy of compile_commands.json
that adds `-include <header>` to every C++ command, without modifying the source
or build trees of the original corpus."""

import argparse
import json
import os
import pathlib
import shutil


def main() -> None:
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--corpus-dir", required=True, type=pathlib.Path,
                   help="Original corpus root containing llvm/src and llvm/build")
    p.add_argument("--out-corpus-dir", required=True, type=pathlib.Path,
                   help="Destination proxy corpus root (passed as SLIP_CORPUS_DIR)")
    p.add_argument("--header", required=True, type=pathlib.Path,
                   help="Header file to force-include into every C++ compile command")
    p.add_argument("--under-build", action="store_true",
                   help="Copy the header into <out-corpus-dir>/llvm/build/<name> so it lies under rebuilt=["build"]")
    args = p.parse_args()

    orig_llvm = args.corpus_dir.resolve() / "llvm"
    out_llvm = args.out_corpus_dir.resolve() / "llvm"
    out_llvm.mkdir(parents=True, exist_ok=True)

    src_link = out_llvm / "src"
    if src_link.exists() or src_link.is_symlink():
        src_link.unlink()
    src_link.symlink_to(orig_llvm / "src")

    out_build = out_llvm / "build"
    if out_build.exists():
        shutil.rmtree(out_build)
    # Hardlink the original build tree so rebuilt=["build"] paths canonicalize
    # inside the proxy build tree while keeping the original corpus untouched.
    shutil.copytree(orig_llvm / "build", out_build, copy_function=os.link)
    (out_build / "compile_commands.json").unlink()

    if args.under_build:
        hdr = out_build / args.header.name
        shutil.copyfile(args.header, hdr)
    else:
        hdr = args.header.resolve()

    old_b = str(orig_llvm / "build")
    new_b = str(out_build)
    src_db = json.loads((orig_llvm / "build" / "compile_commands.json").read_text())
    patched = []
    n_cpp = 0
    for item in src_db:
        it = dict(item)
        it["directory"] = it["directory"].replace(old_b, new_b)
        cmd = it["command"].replace(old_b, new_b)
        first = cmd.split()[0]
        if "clang++" in first or "g++" in first:
            idx = cmd.find(" -c ")
            assert idx != -1, cmd
            cmd = cmd[:idx] + f" -include {hdr}" + cmd[idx:]
            n_cpp += 1
        it["command"] = cmd
        patched.append(it)
    (out_build / "compile_commands.json").write_text(json.dumps(patched, indent=2))
    print(f"patched {n_cpp}/{len(src_db)} C++ commands -> {out_build / 'compile_commands.json'} (header={hdr})")


if __name__ == "__main__":
    main()
