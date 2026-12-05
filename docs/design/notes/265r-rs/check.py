#!/usr/bin/env python3
"""Proof run for design 265r. From this directory, rustc 1.95.0 on PATH:

    python3 -I check.py

Each model file is compiled alone. rustc's errors, as (file, line, code),
must equal the file's marks:
  `//~ E0616` at the end of a line: that line fails with that code;
  `//@ kernel-call E0308` in the header: the kernel's own call of
      `crate::inclusions::build(` fails with that code;
  `//@ self E0428`: one error with that code somewhere in the file
      (`E----`: an error without a code).
ok.rs must build clean and its assertions hold (every read is counted).
"""
import re, subprocess, sys, os

MODELS = ["refused_reads", "refused_patterns", "refused_index", "sig_alias", "sig_generic",
          "sig_generic_where", "sig_impl_trait", "sig_extra_param", "mount_twice",
          "extern_macro", "smuggle_borrow"]
os.makedirs("out", exist_ok=True)
subprocess.run(["rustc", "--edition", "2024", "--crate-type", "rlib", "--crate-name", "evil",
                "evil/evil.rs", "--out-dir", "out"], check=True)
call = next(i for i, l in enumerate(open("kernel_record.rs"), 1) if "crate::inclusions::build(" in l)
bad = 0
for m in MODELS:
    src = open(m + ".rs").read().split("\n")
    want = set()
    for i, l in enumerate(src, 1):
        if (k := re.search(r"//~ (E[0-9]{4})\s*$", l)) and not l.lstrip().startswith("//"):
            want.add((m + ".rs", i, k.group(1)))
        if k := re.match(r"//@ kernel-call (E[0-9]{4})", l):
            want.add(("kernel_record.rs", call, k.group(1)))
        if k := re.match(r"//@ self (E[0-9-]{4,5})", l):
            want.add((m + ".rs", None, k.group(1)))
    err = subprocess.run(["rustc", "--edition", "2024", "--emit=metadata", "--error-format=short",
                          "--extern", "evil=out/libevil.rlib", m + ".rs", "--out-dir", "out"],
                         capture_output=True, text=True).stderr
    got = set()
    for l in err.split("\n"):
        if k := re.match(r"([^:]+):(\d+):\d+: error(?:\[(E\d{4})\])?: (?!aborting)", l):
            got.add((k.group(1), int(k.group(2)), k.group(3) or "E----"))
    anyline = {(f, c) for f, n, c in want if n is None}
    got = {(f, None, c) if (f, c) in anyline else (f, n, c) for f, n, c in got}
    if got == want:
        print(f"{m}: refused as marked ({len(want)} error(s))")
    else:
        bad = 1
        print(f"{m}: MISMATCH\n  only rustc: {sorted(got - want, key=str)}\n  only marks: {sorted(want - got, key=str)}")
r = subprocess.run(["rustc", "--edition", "2024", "--crate-type", "lib", "--emit=metadata",
                    "--error-format=short", "mount_both/lib.rs", "--out-dir", "out"],
                   capture_output=True, text=True).stderr
ok = "error[E0761]" in r
print("mount_both: refused (E0761)" if ok else "mount_both: MISMATCH"); bad |= not ok
r = subprocess.run(["rustc", "--edition", "2024", "-D", "warnings", "ok.rs", "-o", "out/ok"],
                   capture_output=True, text=True)
if r.returncode or r.stderr.strip():
    bad = 1; print("ok.rs: does not build clean\n" + r.stderr)
else:
    bad |= subprocess.run(["./out/ok"]).returncode
r = subprocess.run(["rustc", "--edition", "2024", "--extern", "evil=out/libevil.rlib",
                    "e1_extern_direct.rs", "-o", "out/e1"], capture_output=True, text=True)
out = subprocess.run(["./out/e1"], capture_output=True, text=True).stdout.strip() if not r.returncode else "no build"
print(f"e1_extern_direct: compiles and prints `{out}` (the redirect works: clause 3 of the lint is needed)")
bad |= out != "direct: 0"
sys.exit(bad)
