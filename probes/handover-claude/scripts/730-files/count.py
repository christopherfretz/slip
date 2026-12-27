"""python3 count.py <report of slip verify>

What keeps each reader of a verify report from being accepted: the counts of the readers, the kinds of the findings, and the
readers grouped by the set of causes that are left."""
import collections, json, os, sys

d = json.load(open(sys.argv[1]))
left = [r for r in d['not_verified'] if r.get('not_waived')]
print(f"{d['observers']['selected']} readers: {d['observers']['selected'] - len(left)} without a cause left (accepted), {len(left)} not")
print('findings', dict(collections.Counter(g['kind'] for g in d['findings']['groups'])))
for title, pick in (
        ('readers with the kind among their causes', lambda c: {x['kind'] for x in c}),
        ('readers with the cause', lambda c: {x['cause'] for x in c})):
    n = collections.Counter(k for r in left for k in pick(r['not_waived']))
    print(title, dict(n.most_common()))
by = collections.defaultdict(list)
for r in left:
    by[tuple(sorted((x['kind'], x['cause']) for x in r['not_waived']))].append(os.path.basename(r['main']))
for causes, readers in sorted(by.items(), key=lambda x: -len(x[1])):
    print(len(readers), *sorted(readers))
    for kind, cause in causes:
        print('     ', kind, '|', cause)
