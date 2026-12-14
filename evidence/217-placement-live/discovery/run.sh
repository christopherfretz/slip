#!/usr/bin/env bash
set -euo pipefail
slip_bin=$(realpath "${1:?usage: run.sh SLIP EMPTY_OUTPUT_DIRECTORY}")
output_dir=$(realpath -m "${2:?missing output directory}")
compiler=$(command -v "${CXX:-clang++}")
source_dir=$(cd -- "$(dirname -- "$0")" && pwd)
mkdir -p "$output_dir/input"
cp "$source_dir"/{placement.h,first.cpp,second.cpp,policy} "$output_dir/input/"
python3 - "$output_dir/input" "$compiler" <<'PY'
import json
from pathlib import Path
import sys

root = Path(sys.argv[1])
compiler = sys.argv[2]
commands = []
for file in (root / 'first.cpp', root / 'second.cpp'):
    commands.append({
        'directory': str(root),
        'file': str(file),
        'arguments': [compiler, '-std=c++17', '-c', str(file)],
    })
(root / 'compile_commands.json').write_text(json.dumps(commands))
PY
SLIP_HARNESS=1 "$slip_bin" migrate run \
    --from legacy --to acme -j 1 --closed-world --placement-assumptions \
    --db "$output_dir/input/compile_commands.json" --owned "$output_dir/input" \
    --policy "$output_dir/input/policy" --store "$output_dir/store" \
    --summary "$output_dir/summary.json" --patch "$output_dir/change.patch" \
    --vfs "$output_dir/vfs.json"
