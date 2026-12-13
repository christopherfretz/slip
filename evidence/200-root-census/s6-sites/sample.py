import argparse
import csv
import hashlib
from collections import defaultdict
from pathlib import Path

parser = argparse.ArgumentParser()
parser.add_argument('ledger', type=Path)
parser.add_argument('source', type=Path)
parser.add_argument('sample', type=Path)
parser.add_argument('--size', type=int, default=30)
args = parser.parse_args()

with args.ledger.open(newline='') as stream:
    rows = csv.DictReader(stream, delimiter='\t')
    fields = rows.fieldnames
    pairs = defaultdict(list)
    for row in rows:
        pair = tuple(sorted((row['holder'], row['candidate'])))
        pairs[pair].append(row)
assert len(pairs) == 4263, 'all internal pairs should have a published source site'

# Stable hash order samples pairs at equal weight before inspecting any ref or selection.
seed = b'ee2a10248-kind35-sample-v1'
order = sorted(pairs, key=lambda pair: hashlib.sha256(seed + b''.join(bytes.fromhex(key) for key in pair)).digest())
with args.sample.open('w', newline='') as stream:
    writer = csv.DictWriter(stream, fieldnames=fields, delimiter='\t', lineterminator='\n')
    writer.writeheader()
    for pair in order[:args.size]:
        choices = sorted(pairs[pair], key=lambda row: (row['input_digest'] == '-', row['file'], int(row['byte']), row['observer'], row['holder']))
        row = choices[0]
        if row['input_digest'] == '-' or not (args.source / row['file']).is_file():
            raise ValueError(f'missing source identity for pair {pair}')
        writer.writerow(row)
