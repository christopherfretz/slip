#!/usr/bin/env python3
"""THROWAWAY. The image of one judgment as a patch, published or not.

image_patch.py <slip> <store> <overlay id> <relative to> <out.patch>

Every judgment's image is in the store: `overlays/<id>.ovly` and the files'
bytes in `blobs/`. Its id is `overlay` in the summary's
`rounds[].site_ladders.blame[]` (the last one is the last judgment), and in
`site-ladders-<verify round>.json` under `--rounds-dir` while the run goes on.
Apply with `patch -p0` in <relative to>, on the sources that the run read.
"""
import difflib, json, os, subprocess, sys

slip, store, image, top, out = sys.argv[1:]
dump = subprocess.run([slip, "dump", f"{store}/overlays/{image}.ovly"], stdout=subprocess.PIPE, check=True)
files = json.loads(dump.stdout)["sections"]["overlay"]["files"]

count = 0
with open(out, "w", encoding="utf-8", errors="surrogateescape", newline="") as patch:
    for f in files:
        pre, post = f["pre"], f["post"]
        if pre["content"] == post["content"]:
            continue
        with open(f["path"], "rb") as source:
            old = source.read()
        with open(f"{store}/blobs/{post['content']}", "rb") as blob:
            new = blob.read()
        if len(old) != pre["size"] or len(new) != post["size"]:
            sys.exit(f"{f['path']}: not the text that the run read")
        name = os.path.relpath(f["path"], top)
        old, new = (x.split(b"\n") for x in (old, new))
        old, new = ([y + b"\n" for y in x[:-1]] + ([x[-1]] if x[-1] else []) for x in (old, new))
        old, new = ([y.decode("utf-8", "surrogateescape") for y in x] for x in (old, new))
        for line in difflib.unified_diff(old, new, name, name):
            patch.write(line if line.endswith("\n") else line + "\n\\ No newline at end of file\n")
        count += 1
print(f"{count} file(s)")
