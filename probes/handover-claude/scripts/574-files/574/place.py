#!/usr/bin/env python3
"""place.py <out dir>/<case>: carry the pre span of each `static_assert`/include/macro given by TEXT through the overlay's own spans
(first and last byte of the span, each of which must be unchanged) and print the post bytes there."""
import json, pathlib, subprocess, sys
slip = "tmp/slip-main"
for d, f, text, nth in [("w/p71-tie-between-movers","b.cpp","static_assert(true);",0), ("SKIP-ord/u16-assert-names-a-mover","a.cpp","static_assert(sizeof(X) == 1);",0),
  ("SKIP-ord/p30-included-assert-two-openings",None,"#include",1), ("SKIP-ord/u02-assert-one-file","a.cpp","static_assert(true);",0)]:
    r = pathlib.Path(d); s = json.load(open(r/"summary.json")); ov = next((r/"migrate-store/overlays").rglob(s["overlay"]+"*"))
    j = json.loads(subprocess.run([slip,"dump",str(ov)],capture_output=True,text=True).stdout)
    if "-v" in sys.argv: print(json.dumps(j)[:1500])
    body = j["sections"]["overlay"]
    for of in body["files"]:
        p = of["path"]
        if f and not p.endswith("/"+f): continue
        pre = open(p,"rb").read(); post = (r/"migrate-store/blobs"/of["post"]["content"]).read_bytes() if "content" in of["post"] else None
        t = text.encode(); at = -1
        for _ in range(nth+1): at = pre.find(t, at+1)
        if at < 0: continue
        hi = at+len(t) if text != "#include" else pre.index(b"\n", at)
        spans = [(x["pre_lo"],x["pre_hi"],x["post_lo"],x["post_hi"]) for x in of["spans"]]
        def m(b):
            prev = None
            for x in spans:
                if x[1] <= b: prev = x
                elif x[0] <= b: return None
                else: break
            return b if prev is None else prev[3] + b - prev[1]
        a, z = m(at), m(hi-1)
        print(d, p.rsplit("/",1)[1], "pre", (at,hi), "->", None if a is None or z is None else (a, z+1), None if a is None or z is None or post is None else post[a:z+1])
