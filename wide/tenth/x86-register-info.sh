#!/usr/bin/env bash
# x86-register-info.sh TREE KILN WORK [-Ox]: llvm/lib/Target/X86/X86RegisterInfo.cpp by kiln++: exit, wall, peak, last words.
set -uo pipefail
T="$(realpath "$1")" K="$(realpath -s "$2")" O="${4:--O3}" W="$(realpath -m "$3")"; mkdir -p "$W"; cd "$W"
n="x86${O}"
python3 -I - "$T" "$K" "$O" "$W/$n.o" > "$n.cmd" <<'P'
import json, os, shlex, sys
t, k, o, out = sys.argv[1:]
e = next(e for e in json.load(open(os.path.join(t, 'build', 'compile_commands.json'))) if e['file'].endswith('lib/Target/X86/X86RegisterInfo.cpp'))
a = [x for x in shlex.split(e['command']) if x != '-fno-lifetime-dse']
a = ['-std=gnu++23' if x == '-std=c++23' else o if x == '-O3' else x for x in a]
a[0] = k; a.insert(1, '--gcc-install-dir=/usr/lib/gcc/x86_64-linux-gnu/13'); a[a.index('-o') + 1] = out
print('cd %s && exec %s' % (shlex.quote(e['directory']), shlex.join(a)))
P
date -u +%H:%M:%S > "$n.start"
RUST_BACKTRACE=1 /usr/bin/time -v -o "$n.time" bash "$n.cmd" > "$n.out" 2>&1; rc=$?
echo "$n: exit $rc; $(grep -E 'Elapsed|User time|Maximum res' "$n.time" | sed 's/.*: //' | paste -sd' '); $(grep -v '^ ' "$n.out" | tail -3 | cut -c1-300 | paste -sd'|')" | tee -a result.txt
