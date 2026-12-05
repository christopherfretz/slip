"""Compiles the models of this directory and holds rustc to their marks.

Run as `python3 -I check.py` in this directory, rustc 1.95.0 on PATH (or
`$RUSTC`). A `//~ E0000` at the end of a line means that line fails with
that code; a model without marks must build with `-D warnings` and run.
Output goes to `$OUT` (default: `/build/slip-helper/fable-265r2/out`).
"""
import os
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.environ.get("OUT") or "/build/slip-helper/fable-265r2/out"
RUSTC = os.environ.get("RUSTC") or "rustc"
MODELS = ["ok_digest.rs", "refused_store.rs", "refused_store_names.rs", "refused_buffer.rs", "second_mount.rs"]


def main():
    os.makedirs(OUT, exist_ok=True)
    failed = False
    for name in MODELS:
        text = open(os.path.join(HERE, name)).read().splitlines()
        want = {(i + 1, m.group(1)) for i, line in enumerate(text) if (m := re.search(r"//~ (E\d{4})$", line))}
        stem = name[:-3]
        if want:
            cmd = [RUSTC, "--edition", "2024", "--emit=metadata", "--error-format=short", "-o", os.path.join(OUT, stem + ".rmeta"), name]
        else:
            cmd = [RUSTC, "--edition", "2024", "-D", "warnings", "-o", os.path.join(OUT, stem), name]
        r = subprocess.run(cmd, cwd=HERE, capture_output=True, text=True)
        got = {(int(m.group(1)), m.group(2)) for m in re.finditer(r"^%s:(\d+):\d+: error\[(E\d{4})\]" % re.escape(name), r.stderr, re.M)}
        if want:
            ok = got == want
            print(f"{name}: {'refused as marked' if ok else 'MISMATCH'} ({len(got)} errors)")
            if not ok:
                print("  missing", sorted(want - got), "unexpected", sorted(got - want))
        else:
            ok = r.returncode == 0
            if ok:
                run = subprocess.run([os.path.join(OUT, stem)], capture_output=True, text=True)
                ok = run.returncode == 0
                print(f"{name}: {'clean, ' + run.stdout.strip() if ok else 'FAILED ' + run.stderr}")
            else:
                print(f"{name}: DOES NOT BUILD\n{r.stderr}")
        failed |= not ok
    sys.exit(1 if failed else 0)


main()
