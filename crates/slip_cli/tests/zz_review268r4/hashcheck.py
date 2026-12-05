# Recompute the evidence's sources-fnv1a64 from gen_impl.py over the TSV's own key order; dump shapes.
import sys, os
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import gen_impl as gen
tsv, out = sys.argv[1], sys.argv[2]
T = ["xa", "aa", "xl", "al"]
fnv = 0xcbf29ce484222325
def h(b):
    global fnv
    for x in b:
        fnv ^= x; fnv = (fnv * 0x100000001b3) & 0xffffffffffffffff
rec = None; n = 0
for line in open(tsv):
    if line.startswith('# sources-fnv1a64 '): rec = line.split()[2]
    if line.startswith('#') or line.startswith('shape\t'): continue
    row = line.split('\t')[0]
    fam, sp, ent, pos = row.split('-')
    for t in T:
        key = f"{row}-{t}"
        pre = gen.source(fam, sp, ent, pos, "legacy", False); post = gen.source(fam, sp, ent, pos, "acme", True)
        h(key.encode()); h(b'\0'); h(pre.encode()); h(b'\0'); h(post.encode()); h(b'\0')
        d = os.path.join(out, key); os.makedirs(d + "/pre", exist_ok=True); os.makedirs(d + "/post", exist_ok=True)
        open(d + "/pre/m.cpp", "w").write(pre); open(d + "/post/m.cpp", "w").write(post)
        open(d + "/flags", "w").write(f"--target={gen.TGT[t]}\n"); n += 1
print(n, f"{fnv:016x}", "recorded", rec, "MATCH" if rec == f"{fnv:016x}" else "DIFF")
