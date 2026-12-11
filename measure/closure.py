"""Link closure of CMake targets from Makefile2 + compile_commands.json.
usage: closure.py <build> <src-root> <Target>... ; prints units relative to src-root."""
import json, re, sys, collections
build, root, roots = sys.argv[1], sys.argv[2].rstrip('/') + '/', sys.argv[3:]
deps = collections.defaultdict(set); byname = collections.defaultdict(set)
pat = re.compile(r'^(\S+?/CMakeFiles/([^/]+)\.dir|CMakeFiles/([^/]+)\.dir)/all: (\S+)/all$')
for line in open(f'{build}/CMakeFiles/Makefile2'):
    m = pat.match(line.rstrip('\n'))
    if m:
        deps[m.group(1)].add(m.group(4))
# target dirs by name
for line in open(f'{build}/CMakeFiles/TargetDirectories.txt'):
    d = line.strip()
    rel = d[len(build)+1:] if d.startswith(build + '/') else d
    name = rel.rsplit('/', 1)[-1][:-4]
    byname[name].add(rel)
srcs = collections.defaultdict(set)
for e in json.load(open(f'{build}/compile_commands.json')):
    o = e['output']; i = o.find('.dir/')
    if i < 0: continue
    f = e['file']
    assert f.startswith(root), f
    srcs[o[:i+4]].add(f[len(root):])
seen = set(); stack = []
for r in roots:
    assert len(byname[r]) == 1, (r, byname[r]); stack += list(byname[r])
while stack:
    t = stack.pop()
    if t in seen: continue
    seen.add(t); stack += deps.get(t, ())
units = set()
for t in seen: units |= srcs.get(t, set())
sys.stderr.write(f'{len(seen)} targets: ' + ' '.join(sorted(t.rsplit("/",1)[-1][:-4] for t in seen)) + '\n')
for u in sorted(units): print(u)
