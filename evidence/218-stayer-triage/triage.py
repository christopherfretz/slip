"""Rebuild the R2 tables from two stores, survey.tsv and sites.rs output."""
from collections import Counter, defaultdict
from functools import cache
from pathlib import Path
import json
import re
import sys

base = Path(sys.argv[1])
summary = json.loads((base / 'r2store/summary.json').read_text())
prior = json.loads((base / 'r1store/summary.json').read_text())
store = base / 'r2store/migrate-store'
census = summary['stayer_census']
assert summary['plan'].startswith('4ffa1621') and summary['rounds_run'] == 8


def records(path):
    with path.open() as data:
        for line in data:
            yield line.rstrip('\n').split('\t')


def save(path, header, data):
    with Path(path).open('w') as out:
        print(*header.split(), sep='\t', file=out)
        for row in data:
            print(*row, sep='\t', file=out)


files = defaultdict(set)
units = set()
edges = defaultdict(set)
for tag, a, b, c, d in records(base / 'survey.tsv'):
    if tag == 'owner':
        if c == 'true':
            files[a].add(b)
        if d == 'true':
            units.add(a)
    else:
        assert tag == 'edge'
        edges[frozenset((a, b))].add((c, d))

stays = {x[3]: x for x in records(store / 'stay-explain.8') if len(x) == 6}
assert set(stays) == set(summary['sides']['stayers'])
owned = units & files.keys()
moved = set(summary['sides']['movers'])
held = owned & stays.keys()
assert owned == held | moved and not held & moved
assert (len(owned), len(held), len(moved)) == (3889, 2221, 1668)
lost = set(prior['sides']['movers']) & held
assert len(lost) == 55 and len(moved - set(prior['sides']['movers'])) == 1


def arm(k):
    return stays[k][1].split('[')[0]


def rule(k):
    return stays[k][0] + ':' + arm(k)


assert Counter(map(rule, held)) == census['by_rule']
assert all(not (pair & held) or pair <= held for pair in edges)
assert sum(map(len, edges.values())) == 5000 and len(edges) == 4984
assert len({site for group in edges.values() for site in group}) == 865

# Site lines include deferred claims. Only the first-adopted key and
# its ledger classes establish a direct pin. Retain candidate locations.
geometry = defaultdict(set)
certs = set()
for r, f, lo, hi, tag, k, observers in records(base / 'geometry.tsv'):
    if tag == 'cert' and r == '6':
        certs.add((f, lo, hi))
    elif tag not in {'edit', 'cert', 'guard'}:
        geometry[int(r), f, lo, hi, tag].add(k)
pins = {}
sites = defaultdict(set)
active_count = {}
for r in range(1, 8):
    lines = list(records(store / f'pins-explain.{r}'))
    for x in lines:
        if x[0] == 'pin' and x[1] not in pins:
            pins[x[1]] = (r, x[3][8:].split(','))
            active_count[x[1]] = int(x[2][6:])
    for x in lines:
        if x[0] != 'site':
            continue
        f = x[3].split('/llvm/', 1)[1]
        keys = geometry[r, f, x[4], x[5], x[2]]
        assert len(keys) == int(x[7][5:])
        why = x[2] if x[1] == 'site_refused' else x[1]
        for k in keys:
            if k not in pins or pins[k][0] != r or why not in pins[k][1]:
                continue
            code = why + (':' + x[-1][6:] if why == 'spell_rejected' else '')
            sites[k].add((f, x[4], x[5], code, x[8][4:], x[9][6:]))

# The withheld r6 image has reports but no edits. R1 published the same
# candidate. Join r6 certificate ranges to its edit subjects and R2 losses.
def overlay(path, run):
    digest = run['rounds'][5]['judge_passes'][0]['overlay']
    data = (base / path / 'migrate-store/overlays' / (digest + '.ovly')).read_bytes()
    # Normalize identically sized redactions in the two published archives.
    # Ignore the parent EditSet ID (bytes 20..52) and the content trailer.
    assert data[8:12] == b'OVLY'
    body = data[52:-32]
    prefix = body[:body.index(b'/corpus/llvm/')].rsplit(b'/', 2)[-1]
    return body.replace(b'/' + prefix + b'/corpus/llvm/', b'/REDACTED/corpus/llvm/')


assert overlay('r1store', prior) == overlay('r2store', summary)
assert len(certs) == 23
matched = set()
for r, f, lo, hi, tag, k, observers in records(base / 'geometry1.tsv'):
    if tag == 'edit' and (f, lo, hi) in certs:
        matched.add((f, lo, hi))
        if k in lost and arm(k) == 'pin':
            sites[k].add((f, lo, hi, 'stringized_argument_mismatch', '-', 'true'))
            pins.setdefault(k, (6, []))
assert matched == certs
assert set(pins) == {k for k in stays if arm(k) == 'pin'}
assert Counter(r for r, _ in pins.values()) == {r['round']: r['pins_added'] for r in summary['rounds'] if r['pins_added']}
classes = {k: {x[3] for x in v} for k, v in sites.items()}
lookup = 'spell_rejected:admit_image_lookup_failed'
# Exactly three keys have two feasible spell codes and one active site.
# The residual class totals force all three choices uniquely.
ambiguous = {k for k in held & classes.keys() if sum(c.startswith('spell_rejected:') for c in classes[k]) > 1}
assert len(ambiguous) == 3
residual = Counter(census['pinned_by_class'])
residual.subtract(','.join(sorted(classes[k])) for k in held & classes.keys() - ambiguous)
for k in sorted(ambiguous, key=lambda t: sum(residual[c] > 0 for c in classes[t])):
    assert active_count[k] == 1
    feasible = [c for c in classes[k] if residual[c] > 0]
    assert len(feasible) == 1
    classes[k] = set(feasible)
    residual[feasible[0]] -= 1
assert not any(residual.values())
cause = {k: ','.join(sorted(cs)) for k, cs in classes.items()}
assert Counter(cause[k] for k in held & pins.keys()) == census['pinned_by_class']


def parents(k):
    if stays[k][0] in ('S1g', 'S2') or arm(k) == 'pin':
        return ()
    return tuple(re.findall(r'[a-f0-9]{64}(?=;|$)', stays[k][4]))


@cache
def chain(k):
    assert k in held
    if arm(k) == 'ordinary_lookup':
        assert frozenset((k, *parents(k))) in edges
    return {k}.union(*(chain(t) for t in parents(k)))


def roots(k):
    return {t for t in chain(k) if not parents(t)}


def truncated(k):
    return any(stays[t][0] == 'S4' and int(stays[t][4][4:].split(':')[0]) > len(parents(t)) for t in chain(k))


def family(t):
    if t not in pins:
        return stays[t][2] if stays[t][0] == 'S2' else 'rebuilt'
    c = cause[t]
    if pins[t][0] >= 6:
        return 'F2'
    if c == lookup:
        return 'image lookup'
    if c == 'spell_rejected:anchor_unnamed':
        return 'unnamed anchor'
    if c == 'rebuilt':
        return 'rebuilt'
    if 'declarator_placement_unknown' in c or 'directive_visibility_unknown' in c:
        return 'declarator or directive'
    if 'macro_body' in c:
        return 'macro body'
    if 'stay_not_honoured' in c:
        return 'opening'
    return 'other'


def bucket(k):
    if k in lost:
        return 'F2 losses'
    if truncated(k):
        return 'truncated S4 chain'
    types = {family(t) for t in roots(k)}
    return next(iter(types)) if len(types) == 1 else 'multiple families'


def route(k):
    return any(stays[t][0] == 'S4' or arm(t) == 'ordinary_lookup' for t in chain(k))


def only_file(k):
    paths = {v[0] for v in sites[k] if v[3] in classes[k]}
    return next(iter(paths)) if len(paths) == 1 else '-'


def joined(values):
    return '|'.join(sorted(set(values)))


def output(k):
    return (k, stays[k][2], joined(files[k]), rule(k), joined(parents(k)), joined(roots(k)),
            joined(cause.get(t, rule(t)) for t in roots(k)), bucket(k), int(route(k)), int(truncated(k)))


save('stayers.tsv', 'key name owned_files first_rule via roots root_classes bucket ordinary_or_adl truncated_s4',
     (output(k) for k in sorted(held)))
save('pins.tsv', 'key round classes active_ledger_sites candidate_file_ranges',
     ((k, pins[k][0], cause[k], active_count.get(k, 0),
       joined(f'{f}@{lo}-{hi}' for f, lo, hi, c, _, _ in sites[k] if c in classes[k]))
      for k in sorted(held & pins.keys())))
groups = defaultdict(set)
for k in held:
    groups[bucket(k)].add(k)
save('buckets.tsv', 'bucket total seeds ordinary_or_adl',
     ((g, len(ks), sum(not parents(k) for k in ks), sum(map(route, ks)))
      for g, ks in sorted(groups.items(), key=lambda kv: (-len(kv[1]), kv[0]))))
by_file = Counter((joined(files[k]), bucket(k)) for k in held)
save('owners.tsv', 'owned_files bucket count', ((*k, n) for k, n in sorted(by_file.items()) if n > 0))
cohorts = defaultdict(set)
for k in groups['image lookup']:
    if len(roots(k)) == 1 and not route(k):
        t, = roots(k)
        if only_file(t) != '-':
            cohorts[only_file(t)].add(k)
save('lookup.tsv', 'refusal_file direct total',
     ((f, len(ks & pins.keys()), len(ks)) for f, ks in sorted(cohorts.items(), key=lambda kv: (-len(kv[1]), kv[0]))))
yaml = cohorts['src/llvm/include/llvm/Support/YAMLTraits.h']
assert len(yaml) == 91 and len(yaml & pins.keys()) == 13
assert Counter(arm(k) for k in yaml) == {'pin': 13, 'primary_to_dependent': 78}
for k in yaml & pins.keys():
    assert pins[k][0] == 1 and all(x[5] == 'false' for x in sites[k])
save('yaml.tsv', 'root name active_sites candidate_sites readers total',
     ((t, stays[t][2], active_count[t], len(sites[t]), joined(x[4] for x in sites[t]),
       sum(roots(k) == {t} for k in yaml)) for t in sorted(yaml & pins.keys())))

# Match exact refusing readers to the four macro sites, independently of names.
target = 'src/llvm/include/llvm/Support/YAMLTraits.h'
readers = defaultdict(set)
for r, f, lo, hi, tag, k, obs in records(base / 'geometry.tsv'):
    if r == '1' and f == target:
        readers[tag, lo, hi].update(obs.split(','))
five = {x['observer'] for x in summary['units'] if x['main_path'].split('/')[-1]
        in {'Timer.cpp', 'Statistic.cpp', 'YAMLTraits.cpp', 'AMDGPUMetadata.cpp', 'YAMLIOTest.cpp'}}
assert len(five) == 5
matching = {t for t in yaml & pins.keys()
            if all(readers['spell_rejected', lo, hi] == five for _, lo, hi, *_ in sites[t])}
assert len(matching) == 12 and sum(roots(k) <= matching for k in yaml) == 90
assert sum(active_count[t] for t in matching) == 28
for lo in (73333, 73386, 73439, 73492):
    assert readers['macro_body', str(lo), str(lo + 33)] == five
value = next(k for k in held if stays[k][2] == 'llvm::Value')
assert sum(value in roots(k) for k in held) == 1374
assert {p for e in edges if value in e for p in edges[e]} == {('src/llvm/include/llvm/IR/Value.h', '6021')}
assert sum(value in e for e in edges) == 8
component = {value}
while True:
    more = component.union(*(e for e in edges if component & e))
    if component == more:
        break
    component = more
assert len(component) == 711 and not component & pins.keys()
assert sum(len(group) for group in groups.values()) == len(held)
print(f'Validated {len(held)} stayers, {len(held & pins.keys())} owned pins and {len(matching)} YAML roots.')
