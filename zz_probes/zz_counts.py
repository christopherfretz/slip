# Per-binary libtest counts from an xtask ci log and a cargo test log.
import re, sys
R = re.compile(r'test result: (\w+)\. (\d+) passed; (\d+) failed; (\d+) ignored; (\d+) measured; (\d+) filtered out')
def parse(path, kind):
    res = {}; cur = None; order = []
    for line in open(path, errors='replace'):
        line = line.rstrip('\n')
        if kind == 'xtask':
            m = re.match(r'^Running (.*) \((/build/slip-helper/target-rev-206/[^)]*)\)$', line)
        else:
            m = re.match(r'^\s+Running (?:unittests )?(.*) \(([^)]*)\)$', line)
        if m:
            cur = m.group(2).rsplit('/', 1)[-1]; res.setdefault(cur, []); order.append(cur); continue
        if re.match(r'^\s+Doc-tests ', line): cur = None; continue
        m = R.search(line)
        if m and cur is not None:
            res[cur].append(tuple(int(x) for x in m.groups()[1:5]))
    return res
a = parse(sys.argv[1], 'xtask'); b = parse(sys.argv[2], 'cargo')
print('binaries xtask', len(a), 'cargo', len(b))
print('only xtask', sorted(set(a) - set(b))); print('only cargo', sorted(set(b) - set(a)))
diff = 0; tot = [0, 0, 0, 0]; nores = []
rows = []
for k in sorted(set(a) & set(b)):
    if a[k] != b[k]:
        diff += 1; print('DIFF', k, a[k], b[k])
    if not a[k]: nores.append(k)
    for r in a[k]:
        for i in range(4): tot[i] += r[i]
    rows.append((k, a[k], b[k]))
print('per-binary diffs', diff, 'totals passed/failed/ignored/measured', tot, 'no libtest summary (harness=false?)', nores)
if len(sys.argv) > 3:
    with open(sys.argv[3], 'w') as f:
        for k, x, y in rows: f.write(f'{k}\t{x}\t{y}\n')
