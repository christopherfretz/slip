import re, sys, pathlib
L = pathlib.Path("/Volumes/AgentWork/slip-helper/.build/review-180/c/mut/rt")
def fails(m):
    d = (L / f"{m}.digest.log").read_text(errors="replace") if (L / f"{m}.digest.log").exists() else ""
    c = (L / f"{m}.cli.log").read_text(errors="replace") if (L / f"{m}.cli.log").exists() else ""
    dirs = set(re.findall(r"^(rules/\S+): \[", d, re.M))
    zz = set(re.findall(r"not (?:closed|refused): \[([^\]]*)\]", d))
    tests = set(re.findall(r"^test (\S+) \.\.\. FAILED", d + c, re.M))
    killed137 = "137" in (d + c) and "signal: 9" in (d + c)
    return dirs, zz, tests, killed137, "capped-run" in (d + c) and "killed" in (d+c)
base = fails("base")
for m in sys.argv[1:]:
    dirs, zz, tests, k, cap = fails(m)
    nd = sorted(dirs - base[0]); gone = sorted(base[0] - dirs)
    nz = sorted(zz - base[1]); nt = sorted(tests - base[2])
    print(f"## {m}: new dirs {len(nd)}; fixed dirs {len(gone)}; zz {nz}; tests {nt}; 137={k} cap={cap}")
    for x in nd[:40]: print("   +", x)
    for x in gone[:20]: print("   -", x)
