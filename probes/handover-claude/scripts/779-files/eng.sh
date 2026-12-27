# eng.sh <slip> <tag> [case…]: engine only, all standards
sed "s/for m in MODES for s in/for m in ['engine'] for s in/" p.py > p-eng.py; python3 p-eng.py "$@"
