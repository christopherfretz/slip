import sys, subprocess, re, difflib, os
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
TOK = re.compile(r"^(\S+) '(.*)'\t")
def toks(p, std="c++20"):
    r = subprocess.run(["clang++-19", f"-std={std}", "-w", "-ferror-limit=0", "-Xclang", "-dump-tokens", "-fsyntax-only", "-x", "c++", p], capture_output=True, text=True, errors="replace")
    return [m.group(2) for m in map(TOK.match, r.stderr.splitlines()) if m]
seen = set()
for line in open(sys.argv[1]):
    if not line.startswith("MISMATCH"): continue
    _, d, f, std = line.split()
    if std != "c++20" or (d, f) in seen: continue
    seen.add((d, f))
    a, b = toks(os.path.join(d, "root.cc")), toks(os.path.join(d, f))
    sm = difflib.SequenceMatcher(a=a, b=b, autojunk=False)
    ops = [(t, " ".join(a[i1:i2]), " ".join(b[j1:j2])) for t, i1, i2, j1, j2 in sm.get_opcodes() if t != "equal"]
    print(os.path.basename(d), f, ops[:4])
