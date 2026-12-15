"""Keep only the diagnostic lines of matched readers. No paths or raw source."""
from pathlib import Path
import sys

out = Path(sys.argv[1])
rows = [r.split('\t') for r in (out/'replay.tsv').read_text().splitlines()]
readers = {r[1]: r[2] for r in rows if r[0] == 'reader'}
checked = {r[2]: int(r[1]) for r in rows if r[0] == 'checked'}
assert checked and checked.keys() == readers.keys()
with (out/'traces.tsv').open('w') as dest:
    for key, name in readers.items():
        lines = (out/f'round-{checked[key]}'/f'{key}.trace').read_text().splitlines()
        rows = [line[4:] for line in lines if line.startswith('wpD ')]
        assert any(row.startswith(f'image {name} ') for row in rows), name
        for row in rows:
            assert '/' not in row and '\\' not in row and '\t' not in row, row
            print(name, row, sep='\t', file=dest)
