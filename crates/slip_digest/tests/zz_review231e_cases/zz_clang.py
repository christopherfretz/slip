# For each <dir>/<name>.raw.cpp (void_t spelling) and <name>.cpp (VT spelling):
# A and B compile, -DPROOF -DB fires "binds Base::X", twin (::X -> ::Nope) rejected.
import os, re, subprocess, sys
d = sys.argv[1]
head = sys.argv[2]
W = sys.argv[3]; os.makedirs(W, exist_ok=True)
open(W + '/head.h', 'w').write(open(head).read())
def cc(text, std, defs):
    p = W + '/t.cpp'
    open(p, 'w').write(text)
    r = subprocess.run(['clang++-19', '-std=' + std, '-fsyntax-only', '-Wno-c++20-extensions', *defs, p], capture_output=True, text=True, cwd=W)
    return r.returncode == 0, r.stderr
for f in sorted(os.listdir(d)):
    if not f.endswith('.raw.cpp'): continue
    name = f[:-8]
    raw = open(d + '/' + f).read(); vt = open(d + '/' + name + '.cpp').read()
    std = re.search(r'// std: (\S+)', raw).group(1)
    a, ea = cc(raw, std, []); b, eb = cc(raw, std, ['-DB'])
    pa, _ = cc(vt, std, ['-DPROOF'])
    _, ep = cc(vt, std, ['-DPROOF', '-DB'])
    proved = 'binds Base::X' in ep
    tw, _ = cc(raw.replace('::X', '::Nope'), std, [])
    print(f'{name:40s} A={"ok" if a else "ERR"} B={"ok" if b else "ERR"} PROOF-A={"ok" if pa else "ERR"} PROOF-B={"PROVED" if proved else "no"} twin-clang={"accepts" if tw else "rejects"}')
