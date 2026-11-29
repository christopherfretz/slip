import json, os, re, sys
wt = '/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-191b'
out = '/Volumes/AgentWork/slip-helper/.build/review-191/b/fx'
lines = []
# 1. raw-string C++ sources in written_operators.rs
src = open(os.path.join(wt, 'crates/slip_kiln/tests/written_operators.rs')).read()
n = 0
for m in re.finditer(r'r(#*)"(.*?)"\1', src, re.S):
    body = m.group(2)
    if ';' not in body or len(body) < 40 or 'fn ' in body:
        continue
    n += 1
    d = os.path.join(out, 'wo%03d' % n)
    os.makedirs(d, exist_ok=True)
    open(os.path.join(d, 'main.cpp'), 'w').write(body)
    lines.append((d, 'clang++ -std=c++20 -I. main.cpp', 'main.cpp'))
# 2. digest fixtures mentioning operator
for root, _, files in os.walk(os.path.join(wt, 'crates/slip_digest/tests')):
    for f in files:
        if f.endswith('.cpp'):
            p = os.path.join(root, f)
            if 'operator' in open(p, errors='replace').read():
                lines.append((root, 'clang++ -std=c++20 -I. ' + f, f))
# 3. a few lib/Support TUs
db = json.load(open('/build/slip-helper/corpus/llvm/build/compile_commands.json'))
want = ('StringRef.cpp', 'APInt.cpp', 'raw_ostream.cpp', 'StringMap.cpp', 'SmallVector.cpp')
for e in db:
    if '/lib/Support/' in e['file'] and os.path.basename(e['file']) in want:
        lines.append((e['directory'], e['command'], e['file']))
with open('/Volumes/AgentWork/slip-helper/.build/review-191/b/list.tsv', 'w') as fh:
    for l in lines:
        fh.write('\t'.join(l) + '\n')
print(n, len(lines))
