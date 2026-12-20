"""Read the original withdrawal events, never the terminal recheck."""
import argparse
import json
from pathlib import Path
import subprocess


def dump(path):
    return json.loads(subprocess.check_output([args.slip, 'dump', path]))['sections']


def image(summary, root):
    if not summary.get('overlay'):
        raise ValueError("no published image")
    overlay = dump(root / 'overlays' / (summary['overlay'] + '.ovly'))['overlay']
    return {f['path']: (f['pre'], f['post']) for f in overlay['files'] if f['pre'] != f['post']}


def compare(old, new):
    lost = set(old['sides']['movers']) - set(new['sides']['movers'])
    before = image(old, args.old_store or args.old.parent / 'store')
    after = image(new, store)
    changed = [p for p in sorted(before.keys() | after.keys()) if before.get(p) != after.get(p)]
    print(json.dumps(dict(old_movers_now_staying=sorted(lost & set(new['sides']['stayers'])),
                          old_stayers=old['sides']['stayers'], changed_file_blobs=changed)))


def fields(observer, n, key):
    lines = subprocess.check_output([args.slip, 'units', '--store', store, '--plan', plan,
                                    '--observer', observer, '--round', str(n), '--fields',
                                    '--diff', key], text=True).splitlines()
    values = [x.split('\t') for x in lines]
    first = next((int(x[1]) for x in values if x[0] == 'first_difference'), None)
    if first is None:
        return [x for x in values if len(x) < 4]
    result = {'first_difference': first}
    for side in ('pre', 'post'):
        rows = [x for x in values if len(x) == 7 and x[0] == side and int(x[2]) <= first]
        result[side] = rows[-1][2:6] if rows else None
    return result


def readers():
    paths = {u['observer']: u['main_path'] for u in summary['units']}
    seen = set()
    for item in summary['rounds']:
        ladder = item.get('site_ladders') or {}
        for event in ladder.get('withdrawal', {}).get('events', []):
            n = int(event['verify_round'])
            for observer in event['rejected_readers']:
                if (observer, n) in seen:
                    continue
                seen.add((observer, n))
                src = paths[observer]
                if args.match and args.match not in src:
                    continue
                section = dump(store / 'shards' / plan / f'verify.{n}' / (observer + '.shard'))
                header = section['header']
                if header['observer'] != observer or int(header['round']) != n:
                    raise ValueError("mismatched shard")
                verdict = section.get('verdict') or {}
                findings = verdict.get('findings', [])
                print(json.dumps(dict(reader=src, observer=observer, verify_round=n,
                                      outcome=section['outcome'], listed=len(findings),
                                      total=verdict.get('total'),
                                      not_waived=section.get('causes', {}).get('not_waived'))), flush=True)
                replayed = False
                for f in findings:
                    if f['kind'] not in ('changed', 'removed', 'added'):
                        continue
                    if f['kind'] == 'changed' and (args.all or not replayed):
                        f['fields'] = fields(observer, n, f['key'])
                        replayed = True
                    print(json.dumps(f), flush=True)


parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('summary', type=Path)
parser.add_argument('--store', type=Path)
parser.add_argument('--slip', default='slip')
parser.add_argument('--match', help='substring of reader path')
parser.add_argument('--all', action='store_true', help='replay every changed key, not just the first per reader and round')
parser.add_argument('--old', type=Path, help='also compare final file blobs and movers with an older summary')
parser.add_argument('--old-store', type=Path)
args = parser.parse_args()
store = args.store or args.summary.parent / 'store'
summary = json.loads(args.summary.read_bytes())
plan = summary['plan']
if args.old:
    compare(json.loads(args.old.read_bytes()), summary)
readers()
