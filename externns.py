import os, re, sys
root = sys.argv[1]
exts = {'.h','.hpp','.inc','.def','.cpp','.cc'}
cm = re.compile(r'//[^\n]*|/\*.*?\*/|"(?:\\.|[^"\\\n])*"|\'(?:\\.|[^\'\\\n])*\'', re.S)
tok = re.compile(r'\bnamespace\s+[A-Za-z_][\w:]*\s*\{|extern\s+"(?:C|C\+\+)"\s*\{|extern\s+"(?:C|C\+\+)"|\{|\}')
files = 0; occ = 0; braced = 0; hits = []
for dp, dn, fn in os.walk(root):
    if '/test' in dp or '/unittests' in dp: continue
    for f in fn:
        if os.path.splitext(f)[1] not in exts: continue
        p = os.path.join(dp, f)
        try: s = open(p, encoding='utf-8', errors='replace').read()
        except Exception: continue
        if 'extern "C' not in s: continue
        t = cm.sub(lambda m: m.group(0) if m.group(0).startswith('"C') else (' ' if m.group(0).startswith('/') else '""'), s)
        # keep "C" / "C++" literals: redo with a specific approach
        t = re.sub(r'//[^\n]*|/\*.*?\*/', ' ', s, flags=re.S)
        t = '\n'.join('' if l.lstrip().startswith('#') else l for l in t.split('\n'))
        stack = []; n = 0; nb = 0
        for m in tok.finditer(t):
            g = m.group(0)
            if g.startswith('namespace'): stack.append('ns')
            elif g.startswith('extern') and g.endswith('{'):
                if stack and stack[-1] == 'ns': n += 1; nb += 1
                stack.append('ext')
            elif g.startswith('extern'):
                if stack and stack[-1] == 'ns': n += 1
            elif g == '{': stack.append('o')
            elif g == '}':
                if stack: stack.pop()
        if n:
            files += 1; occ += n; braced += nb; hits.append((n, nb, p))
print("files", files, "occurrences", occ, "braced", braced)
for h in sorted(hits, reverse=True)[:25]: print(*h)
