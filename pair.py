import os, re, sys
root = sys.argv[1]
exts = {'.h','.hpp','.hh','.inc','.def','.ipp','.tcc','.gen',''}
cm = re.compile(r'//[^\n]*|/\*.*?\*/|R"(\w*)\((?:.|\n)*?\)\1"|"(?:\\.|[^"\\\n])*"|\'(?:\\.|[^\'\\\n])*\'', re.S)
for dp, dn, fn in os.walk(root):
    for f in fn:
        e = os.path.splitext(f)[1]
        if e not in exts: continue
        if e == '' and 'include' not in dp: continue
        p = os.path.join(dp, f)
        try: s = open(p, encoding='utf-8', errors='replace').read()
        except Exception: continue
        if len(s) > 400000: continue
        t = cm.sub(lambda m: ' ' if m.group(0).startswith('/') else '""', s)
        # drop preprocessor lines with continuations
        out = []; cont = False
        for l in t.split('\n'):
            if cont or l.lstrip().startswith('#'):
                cont = l.rstrip().endswith('\\'); out.append(''); continue
            out.append(l)
        t2 = '\n'.join(out)
        bal = 0; mn = 0; stack = []
        for m in re.finditer(r'[{}]', t2):
            if m.group(0) == '{':
                bal += 1; stack.append(m.start())
            else:
                bal -= 1
                if stack: stack.pop()
                mn = min(mn, bal)
        kind = []
        if mn < 0: kind.append('CLOSE%d' % mn)
        if stack:
            pre = t2[max(0, stack[-1]-120):stack[-1]]
            if re.search(r'\bnamespace\b[^;{}]*$', pre): kind.append('OPENNS')
            elif re.search(r'extern\s*""\s*$', pre): kind.append('OPENEXTERN')
        if kind:
            print(' '.join(kind), len(s), p)
