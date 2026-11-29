#!/usr/bin/env python3
import re, sys, os
D = "/Volumes/AgentWork/slip-helper/.build/review-106/c/mut/"
HDR = re.compile(r"^((?:differ|equal|indeterminate)/[^:\s]+): ?(.*)$")
def parse(path):
    txt = open(path).read()
    chunks = {}; cur = None
    for line in txt.splitlines():
        m = HDR.match(line)
        if m and not line.startswith("skipped"):
            cur = m.group(1); chunks.setdefault(cur, [])
            if m.group(2): chunks[cur].append(m.group(2))
            continue
        if cur and (line.startswith("side ") or line.startswith("expected") or line.startswith("seen") or line.startswith("  ")):
            chunks[cur].append(line); continue
        if line.startswith("thread ") or line.startswith("---- ") or line.startswith("test result") or line == "":
            cur = None
    fails = set(re.findall(r"^test (\S+) \.\.\. FAILED", txt, re.M))
    err = "error[" in txt or "could not compile" in txt
    return chunks, fails, err
def sideB(ls): return {l for l in ls if l.startswith("side B: indeterminate") or "side B: indeterminate" in l}
base, bfails, _ = parse(D + "BASE.log")
ids = sys.argv[1:] or sorted(f[:-4] for f in os.listdir(D) if f.endswith(".log") and f != "BASE.log")
for i in ids:
    p = D + i + ".log"
    if not os.path.exists(p): continue
    ch, fails, err = parse(p)
    if err: print(f"{i}: COMPILE-ERROR"); continue
    std = sorted(k for k in ch if "/zz_" not in k and k not in base)
    std += sorted(k + "(changed)" for k in ch if "/zz_" not in k and k in base and ch[k] != base[k])
    lib = sorted(fails - bfails)
    lost = sorted(k for k in base if "/zz_" in k and sideB(base[k]) - sideB(ch.get(k, [])) and not sideB(ch.get(k, [])))
    part = sorted(k for k in base if "/zz_" in k and k not in lost and sideB(base[k]) - sideB(ch.get(k, [])))
    newzz = sorted(k for k in ch if "/zz_" in k and k not in base)
    killed = bool(std or lib or lost or newzz)
    print(f"{i}: {'KILLED' if killed else ('weak' if part else 'SURVIVED')} std={std[:6]} lib={lib} zz_lost_all_B={[x.split('/')[-1] for x in lost][:8]} zz_lost_some_B={[x.split('/')[-1] for x in part][:5]} zz_new={[x.split('/')[-1] for x in newzz][:5]}")
