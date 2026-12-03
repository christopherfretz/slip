# WP-231 fix round 1 (design 231r): checks every case of
# crates/slip_digest/tests/common/head231r_cases.rs on clang 19: images A
# and B compile, the named proof fires under -DPROOF -DB, and the Nope
# twin's verdict matches the case's. With --write it writes the fr1/
# proofs (VT-spelled) and fr1/results.txt.
# Run: python3 -I docs/design/notes/231r-cxx/fr1/fr1.py [--write]
import re, subprocess, sys, os, tempfile
CX = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
WT = os.path.normpath(os.path.join(CX, '..', '..', '..', '..'))
CLANG = 'clang++-19'
src = open(WT + '/crates/slip_digest/tests/common/head231r_cases.rs').read()
mx_cd = re.search(r'const MX_CD: &str =\s*"((?:[^"\\]|\\.)*)"', src).group(1)
def unesc(s): return s.encode().decode('unicode_escape')
mx_cd = unesc(mx_cd)
pat = re.compile(r'(Case \{[^C]*?\.\.)?Case::new\(\s*"([^"]+)",\s*"([^"]+)",\s*(\w+)(?:\(\w+\))?,\s*"((?:[^"\\]|\\.)*)",?\s*\)')
write = '--write' in sys.argv
def to_vt(b):
    return re.sub(r'void_t<([^<>]*)>', lambda m: 'VT(' + m.group(1) + ')', b)
def cc(path, std, defs, cwd):
    r = subprocess.run([CLANG, '-std=' + std, '-fsyntax-only', '-Wno-c++20-extensions', *defs, path], capture_output=True, text=True, cwd=cwd)
    m = re.search(r'error: (.*)', r.stderr)
    return 'ok' if r.returncode == 0 else 'ERR:' + (m.group(1)[:50] if m else '?')
tmp_dir = tempfile.TemporaryDirectory(prefix='fr1-')
tmp = tmp_dir.name
os.makedirs(tmp + '/fr1', exist_ok=True)
open(tmp + '/head.h', 'w').write(open(CX + '/head.h').read())
open(tmp + '/fr1/lib.h', 'w').write(mx_cd)
open(tmp + '/fr1/libvt.h', 'w').write(to_vt(mx_cd))
results = []
bad = 0
for m in pat.finditer(src):
    pre, name, proof, nope, body = m.groups()
    body = unesc(body)
    std = 'c++17' if pre and 'c++17' in pre else 'c++20'
    exp_clang_rejects = nope in ('Rejects', 'KilnAccepts')
    # images A/B (void_t spelling)
    p = tmp + '/fr1/' + name + '.cpp'
    open(p, 'w').write('#include "../head.h"\n' + body)
    a = cc(p, std, [], tmp); bb = cc(p, std, ['-DB'], tmp)
    # proof
    vt = to_vt(body).replace('"lib.h"', '"libvt.h"')
    pp = tmp + '/fr1/' + name + '.proof.cpp'
    open(pp, 'w').write('#include "../head.h"\n' + vt)
    pf = cc(pp, std, ['-DPROOF', '-DB'], tmp)
    pa = cc(pp, std, ['-DPROOF'], tmp)
    proved = 'binds Base::X' in subprocess.run([CLANG, '-std=' + std, '-fsyntax-only', '-Wno-c++20-extensions', '-DPROOF', '-DB', pp], capture_output=True, text=True, cwd=tmp).stderr
    if not proved and 'void_t' not in body:
        # A raw spelling: the proof spells the probed type through VT.
        vt = re.sub(r'(?<![<(,] )typename (T|U)::X(?! *[,>])', r'VT(typename \1::X)', body)
        vt = re.sub(r'MX\(typename T::X\)', 'MX(VT(typename T::X))', vt)
        open(pp, 'w').write('#include "../head.h"\n' + vt)
        pa = cc(pp, std, ['-DPROOF'], tmp)
        proved = 'binds Base::X' in subprocess.run([CLANG, '-std=' + std, '-fsyntax-only', '-Wno-c++20-extensions', '-DPROOF', '-DB', pp], capture_output=True, text=True, cwd=tmp).stderr
        if not proved or pa != 'ok':
            vt = re.sub(r'typename (T|U)::X \*', r'VT(typename \1::X) *', body)
            open(pp, 'w').write('#include "../head.h"\n' + vt)
            pa = cc(pp, std, ['-DPROOF'], tmp)
            proved = 'binds Base::X' in subprocess.run([CLANG, '-std=' + std, '-fsyntax-only', '-Wno-c++20-extensions', '-DPROOF', '-DB', pp], capture_output=True, text=True, cwd=tmp).stderr
    # nope twin
    np = tmp + '/fr1/' + name + '.nope.cpp'
    open(np, 'w').write('#include "../head.h"\n' + body.replace('::X', '::Nope').replace('"lib.h"', '"libnope.h"'))
    open(tmp + '/fr1/libnope.h', 'w').write(mx_cd.replace('::X', '::Nope'))
    nv = cc(np, std, [], tmp)
    nope_ok = (nv != 'ok') == exp_clang_rejects
    exists = proof.startswith('fr1/') or os.path.exists(CX + '/' + proof)
    flag = '' if a == 'ok' and bb == 'ok' and pa == 'ok' and proved and nope_ok and exists else '  <== CHECK'
    if flag: bad += 1
    line = f'{name:32s} {std} A={a} B={bb} PROOF-A={pa} PROOF-B={"PROVED" if proved else pf} nope-clang={"rejects" if nv != "ok" else "accepts"} expected={nope}{"" if exists else " MISSING-PROOF " + proof}{flag}'
    print(line); results.append((name, proof, vt, line))
    if write and proof.startswith('fr1/'):
        out = CX + '/' + proof
        if not os.path.exists(out) or name == proof[4:-4]:
            os.makedirs(os.path.dirname(out), exist_ok=True)
            open(out, 'w').write('#include "../head.h"\n' + vt.replace('"libvt.h"', '"lib.h"'))
print('cases', len(results), 'flagged', bad)
if write:
    os.makedirs(CX + '/fr1', exist_ok=True)
    open(CX + '/fr1/lib.h', 'w').write(to_vt(mx_cd))
    with open(CX + '/fr1/results.txt', 'w') as f:
        f.write('# fr1.py (WP-231 fix round 1): every case of crates/slip_digest/tests/common/head231r_cases.rs on clang 19.\n')
        f.write('# A, B: the images (void_t spelling); PROOF-B: the named proof under -DPROOF -DB (PROVED: static_assert on Base::X);\n')
        f.write('# nope-clang: the twin (::X -> ::Nope); expected: the Nope verdict the case states (Kiln half checked by slip_kiln nope_twins).\n')
        for r in results: f.write(r[3] + '\n')
