import os, re, sys
root = sys.argv[1]
exts = {'.h','.hpp','.hh','.inc','.def','.ipp','.tcc','.cpp','.cc','.cxx','.c','.gen',''}
cm = re.compile(r'//[^\n]*|/\*.*?\*/|"(?:\\.|[^"\\\n])*"|\'(?:\\.|[^\'\\\n])*\'', re.S)
ns_open = re.compile(r'\bnamespace\s+[A-Za-z_][\w:]*\s*(?:\[\[[^\]]*\]\]\s*)?\{')
out = []
n = 0
for dp, dn, fn in os.walk(root):
    if '/test' in dp and 'libcxx/include' not in dp:
        pass
    for f in fn:
        e = os.path.splitext(f)[1]
        if e not in exts: continue
        if e == '' and 'libcxx/include' not in dp: continue
        p = os.path.join(dp, f)
        try:
            s = open(p, encoding='utf-8', errors='replace').read()
        except Exception:
            continue
        n += 1
        if 'namespace' not in s and '}' not in s: continue
        t = cm.sub(lambda m: ' ' if m.group(0)[0] in '/' else '""', s)
        # drop preprocessor lines except includes
        lines = [l for l in t.split('\n') if not l.lstrip().startswith('#')]
        t2 = '\n'.join(lines)
        o = t2.count('{'); c = t2.count('}')
        if o != c:
            has_ns = bool(ns_open.search(t2))
            out.append((o - c, has_ns, p))
print("files", n, file=sys.stderr)
for d, h, p in sorted(out, key=lambda x: (not x[1], x[2])):
    print(d, 'NS' if h else '--', p)
