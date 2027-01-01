#!/usr/bin/env python3
"""Are the ten names free in `clang`? Each unit is compiled with `namespace clang { enum X {}; }` for the names after its own text.

    free-names.py ROOT SOURCE-SUBSTRING...      a name that is still a class of `clang`, by a paste too, is an error
"""
import json
import re
import subprocess
import sys
import tempfile

NAMES = 'StringLiteral Type ArrayType FunctionType PointerType VectorType BinaryOperator UnaryOperator ConstantExpr Value'.split()
root = sys.argv[1]
units = {e['file']: e for e in json.load(open(root + '/wide/clang.json')) if any(w in e['file'] for w in sys.argv[2:])}
for f, e in units.items():
    with tempfile.NamedTemporaryFile('w', suffix='.cpp') as t:
        t.write('#include "%s"\n' % f + ''.join('namespace clang { enum %s {}; }\n' % n for n in NAMES))
        t.flush()
        a, skip = [], False
        for x in e['arguments']:
            if skip or x == '-o':
                skip = not skip
            elif x != '-c' and not x.startswith('--gcc-install-dir'):
                a.append(t.name if x.endswith('.cpp') else x)
        p = subprocess.run(a + ['-I' + f.rsplit('/', 1)[0], '-fsyntax-only', '-w', '-O0'], cwd=e['directory'], capture_output=True, text=True)
    taken = sorted({m for x in p.stderr.splitlines() if ' error: ' in x for m in re.findall(r'[‘\'](?:enum clang::|class clang::|clang::)?(\w+)[’\']', x) if m in NAMES})
    print(f.replace(root + '/', ''), 'exit', p.returncode, 'not free:', ' '.join(taken) or 'none')
