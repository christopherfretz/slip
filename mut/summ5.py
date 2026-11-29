import re, sys, pathlib
L = pathlib.Path("/Volumes/AgentWork/slip-helper/.build/review-180/e/mut/rt")
def rd(p): return p.read_text(errors="replace") if p.exists() else ""
def fails(m):
    t = "".join(rd(L / f"{m}.{k}.log") for k in ("digest", "late", "inert", "kiln", "cli"))
    dirs = set(re.findall(r"^(rules/\S+): \[", t, re.M))
    inert = set(re.findall(r"^\s*(\S+/\S+): (?:not inert|differs|digest)", t, re.M))
    tests = set(re.findall(r"^test (\S+) \.\.\. FAILED", t, re.M))
    k = ("signal: 9" in t) or ("status 137" in t) or ("capped-run" in t and "killed" in t)
    return dirs, tests, k, t
base = fails("base")
ms = sys.argv[1:] or [l.split()[0] for l in rd(L / "progress").splitlines() if l.endswith("done")]
for m in ms:
    dirs, tests, k, t = fails(m)
    nd = sorted(dirs - base[0]); nt = sorted(tests - base[1])
    nonzz = [d for d in nd if "/zz_" not in d]; zz = [d for d in nd if "/zz_" in d]
    nt_nonzz = [x for x in nt if not x.startswith("zz") and "zz_d" not in x]
    print(f"## {m}: non-zz dirs {len(nonzz)}, zz dirs {len(zz)}, tests {nt}; killed137={k}")
    for x in nonzz[:12]: print("   +", x)
    for x in zz[:12]: print("   z", x)
    for x in [y for y in nt if y not in nonzz][:14]: print("   t", x)
    if not nonzz and not nt: print("   SURVIVED")
