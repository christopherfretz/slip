import os, re, sys
cm = re.compile(r'//[^\n]*|/\*.*?\*/|R"(\w*)\((?:.|\n)*?\)\1"|"(?:\\.|[^"\\\n])*"|\'(?:\\.|[^\'\\\n])*\'', re.S)
exts = {'.inc', '.def', '.gen', '.ipp', '.tcc', '.h', '.hpp'}
out = []; n = 0
for root in sys.argv[1:]:
    for dp, dn, fn in os.walk(root):
        for f in fn:
            e = os.path.splitext(f)[1]
            if e not in exts: continue
            p = os.path.join(dp, f)
            try: s = open(p, encoding='utf-8', errors='replace').read()
            except Exception: continue
            n += 1
            t = cm.sub(' ', s)
            # join continuation lines, drop preprocessor lines
            t = t.replace('\\\n', ' ')
            lines = [l for l in t.split('\n') if not l.lstrip().startswith('#')]
            t2 = '\n'.join(lines)
            o = t2.count('{'); c = t2.count('}')
            if o != c: out.append((o - c, p))
print("files", n, "unbalanced", len(out), file=sys.stderr)
for d, p in sorted(out, key=lambda x: x[1]): print(d, p)
