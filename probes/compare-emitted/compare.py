#!/usr/bin/env python3
"""Compile the source and the image of a namespace move and compare what the compiler emits. See README."""
import argparse, json, os, re, shlex, subprocess, sys, tempfile, time
from collections import Counter
from concurrent.futures import ProcessPoolExecutor

SYM = re.compile(r'_Z[\w.$]+')
ENT = {'function', 'function_template', 'class', 'class_template', 'partial_specialisation', 'enumeration', 'variable', 'variable_template'}
SEG = r'(?:\(anonymous namespace\)|operator(?:\s*""\s*\w+|\(\)|\[\]| new(?:\[\])?| delete(?:\[\])?|[-+*/%^&|~!=<>,]+)|\w+(?:\[abi:\w+\])*)'
PATH = re.compile(SEG + r'(?:::' + SEG + r')*')


# ---- the entity map -------------------------------------------------------------------------------------------------------------------
def params(s):
    """The parameter list at the start of <s>, in one spelling: `const T &` and `T const&` are the same."""
    if not s.startswith('('):
        return None
    d = 0
    out, cur = [], ''
    for c in s:
        d += c in '(<['
        if d > 1 or c not in '()' or d == 0:
            if c == ',' and d == 1:
                out.append(cur)
                cur = ''
            elif not (d == 1 and c == '('):
                cur += c
        d -= c in ')>]'
        if d == 0:
            break
    out.append(cur)
    r = []
    for p in out:
        p = p.strip().rstrip(')') if p.count(')') > p.count('(') else p.strip()
        m = re.match(r'const ([^*&]+?)\s*([*&].*)?$', p)
        r.append(re.sub(r'\s', '', f'{m[1]} const{m[2] or ""}' if m else p))
    return ','.join(r)


class Moved:
    """Which entities moved: `sides.movers` of the run's summary, joined by unit id with the lines of `slip units --fields`."""

    def __init__(self, summary, units):
        s = json.load(open(summary))
        self.a, self.b = s['from'], s['to']
        movers, stayers = set(s['sides']['movers']), set(s['sides']['stayers'])
        if not movers:
            sys.exit(f'{summary}: nothing moved (stop reason: {s.get("stop_reason")}); there is no image to compare')
        rows, seen = [], set()
        for line in open(units, encoding='utf-8', errors='replace'):
            f = line.rstrip('\n').split('\t')
            seen.add(f[0])
            if len(f) == 8 and f[2] in ENT and f[5].startswith(self.a + '::'):
                rows.append((f[0], f[5], f[7]))
        self.missing = len((movers | stayers) - seen)
        cls = {}
        for i, q, _ in rows:
            cls.setdefault(q, set()).add(i in movers)
        self.names, self.over = {}, {}
        for i, q, name in rows:
            m = i in movers
            k = name.find('::friend ')
            if not m and k > 0:  # a friend first declared in a class goes where the class goes
                m = cls.get(re.sub(r'<.*', '', name[:k])) == {True}
            self.names.setdefault(q, set()).add(m)
            j = name.rfind(q.rsplit('::', 1)[-1] + '(')
            if j >= 0:
                self.over.setdefault((q, params(name[name.index('(', j + len(q.rsplit('::', 1)[-1])):])), set()).add(m)
        self.stay = sorted(q for q, v in self.names.items() if v != {True})
        self.pat = re.compile(r'(?<![\w:])(?:::)?' + re.escape(self.a) + '::')
        self.cache = {}

    def decide(self, text, i):
        """Whether the entity written at text[i:] moved: True, False, or None (the map cannot tell)."""
        path = PATH.match(text, i)
        if not path:
            return None
        n = 1 + self.a.count('::')
        seg = re.findall(SEG, path[0])
        q = '::'.join(seg[:n])
        for x in seg[n:]:
            q += '::' + re.sub(r'\[abi:\w+\]', '', x)
            v = self.names.get(q)
            if v is None:
                continue  # a namespace
            if len(v) == 1:
                return next(iter(v))
            v = self.over.get((q, params(text[i + len(q):])))
            return next(iter(v)) if v and len(v) == 1 else None
        return None

    def mangled(self, sym, unknown):
        """A symbol no demangler reads (g++ 13 writes some). Its root is renamed in the mangled text where that is exact: the symbol
        names nothing that stays, and not the new root, which would change the back references."""
        code = lambda q: ''.join(f'{len(x)}{x}' for x in q.split('::'))
        a, b, last = code(self.a), code(self.b), code(self.a.rsplit('::', 1)[-1])
        if last not in sym:
            return sym
        if sym.count(a) != sym.count(last) or code(self.b.rsplit('::', 1)[-1]) in sym or any(code(q.split('(')[0].rsplit('::', 1)[-1]) in sym for q in self.stay):
            unknown.add(sym)
            return sym
        return sym.replace(a, b)

    def rename(self, text, unknown):
        """<text> as the image writes it. What does not move keeps its name; a name the map cannot tell goes to <unknown>."""
        if text.startswith('_Z'):
            return self.mangled(text, unknown)
        out, p = [], 0
        for m in self.pat.finditer(text):
            i = m.start() + (2 if m[0].startswith('::') else 0)
            v = self.decide(text, i)
            if v is None:
                unknown.add(PATH.match(text, i)[0] if PATH.match(text, i) else text[i:i + 60])
            out += [text[p:i], self.b + '::' if v else self.a + '::']
            p = m.end()
        return ''.join(out) + text[p:]


# ---- what the assembly emits ----------------------------------------------------------------------------------------------------------
def demangled(text):
    names = sorted(set(SYM.findall(text)))
    out = subprocess.run(['c++filt'], input='\n'.join(names) + '\n', capture_output=True, text=True).stdout.split('\n')
    # two constructors or destructors of one class print the same: keep their number
    return {a: b + ''.join('{' + x + '}' for x in re.findall(r'[CD][0-5](?=[EI])', a)) for a, b in zip(names, out)}


ATTR = ('.globl', '.weak', '.local', '.hidden', '.protected', '.internal', '.type', '.comm', '.lcomm', '.set')
SKIP = ('.file', '.ident', '.size', '.p2align', '.align', '.balign', '.addrsig', '.addrsig_sym', '.loc')


def blocks_of(text):
    blocks, attrs, cur, sec = [], Counter(), None, ''
    for l in text.split('\n'):
        if '# ' in l and '.string' not in l and '.asci' not in l:
            l = re.sub(r'\s+# .*$', '', l)
        l = re.sub(r'__cxx_global_var_init(\.\d+)?', '__cxx_global_var_init', l)
        s = l.strip()
        if not s or s.startswith('#'):
            continue
        m = re.match(r'^([^\s:]+):$', l)
        if m:
            n = m[1]
            if n.startswith('.LC') or not n.startswith('.L') or cur is None or cur[1] is None or cur[0] != sec:
                cur = [sec, n, []]
                blocks.append(cur)
            else:
                cur[2].append(n + ':')
            continue
        d = s.split(None, 1)[0]
        if d in ('.section', '.text', '.data', '.bss', '.pushsection', '.popsection', '.previous'):
            sec = s
            if 'init_array' in s:
                cur = [s, '.init_array', []]
                blocks.append(cur)
            else:
                cur = next((b for b in reversed(blocks) if b[0] == sec), None)
        elif d in ATTR:
            attrs[s] += 1
        elif d not in SKIP:
            if cur is None:
                cur = [sec, '(no label) ' + sec, []]
                blocks.append(cur)
            cur[2].append(s)
    return blocks, attrs


def joined(lines):
    """The pieces of one string literal as one."""
    out, buf = [], None
    for l in lines:
        m = re.match(r'\.(ascii|string|asciz)\s+"(.*)"$', l)
        if m:
            buf = (buf or '') + m[2]
            if m[1] != 'ascii':
                out.append('.string "' + buf + '"')
                buf = None
        else:
            if buf is not None:
                out.append('.ascii "' + buf + '"')
                buf = None
            out.append(l)
    return out + (['.ascii "' + buf + '"'] if buf is not None else [])


def emitted(text, dm, ren):
    """entity -> its sections, lines and strings; every symbol demangled and passed through <ren>."""
    blocks, attrs = blocks_of(text)
    blocks = [(sec, n, joined(ls)) for sec, n, ls in blocks]
    memo = {}

    def name(s):
        def one(m):
            if m[0] not in memo:
                memo[m[0]] = ren(dm.get(m[0], m[0]))
            return memo[m[0]]
        return SYM.sub(one, s)

    def show(l):  # a string literal is text, not a name: marked, compared on its own
        return '\1' + l + '\2' if re.match(r'\.(ascii|string)\s', l) else name(l)
    consts = {n: '<' + ' ; '.join(show(x) for x in ls) + '>' for _, n, ls in blocks if n.startswith('.LC')}
    ent, start = {}, []
    for sec, n, ls in blocks:
        if n.startswith('.LC'):
            continue
        sec = re.sub(r',comdat|,@\w+|"[^"]*"|,\d+|%\w+', '', re.sub(r'\s+', ' ', name(sec)))
        if n == '.init_array':
            start.append((sec, tuple(name(x) for x in ls)))
            continue
        key = 'local constant' if n.startswith('.L') else name(n)
        num = {}

        def label(m):
            return consts.get(m[0]) or num.setdefault(m[0], f'.L{len(num)}')
        if key.startswith('typeinfo name for '):
            ls = ['(the mangled name of the type in the symbol)']  # says the same as its symbol
        ent.setdefault(key, []).append((sec, tuple(show(l) if l.startswith(('.ascii', '.string')) else name(re.sub(r'\.L[A-Za-z0-9_.]+', label, l))
                                                   for l in ls)))
    r = {k: sorted(v) for k, v in ent.items()}
    if start:
        r['(start-up order)'] = start
    for a, c in attrs.items():
        a = name(a)
        if '.L' not in a:
            r.setdefault('(attributes)', Counter())[a] += c
    return r


STR = re.compile('\1([^\2]*)\2')


def compare(before, after, moved):
    """(verdict, details) for the assembly texts of the source and of the image."""
    unknown = set()
    d1, d2 = demangled(before), demangled(after)
    to = {}
    for x in d1.values():
        to.setdefault(moved.rename(x, unknown), set()).add(x)
    one = sorted((k, sorted(v)) for k, v in to.items() if len(v) > 1)
    if one and not unknown:
        return 'differs', {'first': one[0][0], 'why': 'two entities of the source have one name in the image', 'names': one[:10]}
    p = emitted(before, d1, lambda x: moved.rename(x, unknown))
    q = emitted(after, d2, lambda x: x)
    texts = Counter()

    def equal(x, y):
        if x == y:
            return True
        if isinstance(x, Counter) or len(x) != len(y):
            return False
        for (s1, l1), (s2, l2) in zip(x, y):
            if s1 != s2 or len(l1) != len(l2):
                return False
            for a, b in zip(l1, l2):
                if a == b:
                    continue
                if STR.sub('\1\2', a) != STR.sub('\1\2', b):
                    return False
                for t, u in zip(STR.findall(a), STR.findall(b)):
                    if t != u:
                        if moved.rename(t, set()) != u:
                            return False
                        texts[(t, u)] += 1
        return True
    bad = [k for k in list(p) + [k for k in q if k not in p] if k not in p or k not in q or not equal(p[k], q[k])]
    info = {'entities': len(p), 'changed_texts': [[*k, n] for k, n in sorted(texts.items())]}
    if unknown:  # before any difference: an unplaced name makes one
        return 'undecided', {**info, 'first': sorted(unknown)[0], 'why': 'the entity map does not tell whether these moved', 'names': sorted(unknown)[:20], 'differing': bad[:50]}
    if bad:
        # the symbols of the bodies tell what the entity named before and names now
        k = bad[0]
        words = lambda e: Counter(l for _, ls in e.get(k, ()) for l in ls) if k != '(attributes)' else e.get(k, Counter())
        u, w = words(p), words(q)
        info.update(first=k, differing=bad[:50], count=len(bad), only='source' if k not in q else 'image' if k not in p else 'both',
                    source=[STR.sub(r'\1', x) for x in (u - w)][:8], image=[STR.sub(r'\1', x) for x in (w - u)][:8])
        return 'differs', info
    return 'equal', info


# ---- compiling ------------------------------------------------------------------------------------------------------------------------
def command(e, cc, trees):
    a = e.get('arguments') or shlex.split(e['command'])
    out = [cc or a[0]]
    if cc and e['file'].endswith('.c'):
        out = [cc.replace('clang++', 'clang').replace('g++', 'gcc')]
    i = 1
    while i < len(a):
        x = a[i]
        if x in ('-o', '-MF', '-MT', '-MQ'):
            i += 2
            continue
        if cc and 'clang' not in cc and x.startswith(('--gcc-install-dir=', '--gcc-toolchain=')):
            i += 1  # clang's own way to name the library; g++ has one
            continue
        if not (x in ('-c', '-MD', '-MMD', '-pedantic', '-fcolor-diagnostics', '-fdiagnostics-color', '--') or x == e['file']
                or (x.startswith('-W') and not x.startswith('-Wp,')) or re.fullmatch(r'-g\w*', x)
                or (i == len(a) - 1 and not x.startswith('-') and a[i - 1] not in ('-I', '-isystem', '-include', '-D', '-U'))):
            out.append(x)
        i += 1
    to = dict(trees)
    pat = re.compile('(?:' + '|'.join(re.escape(x) for x in sorted(to, key=len, reverse=True)) + r')(?=/|$|")')  # whole path parts, one pass
    f, d = e['file'], e['directory']
    f = f if os.path.isabs(f) else os.path.join(d, f)
    out, f, d = [pat.sub(lambda m: to[m[0]], x) for x in out], *(pat.sub(lambda m: to[m[0]], x) for x in (f, d))
    return out + ['-w', *(f'-ffile-prefix-map={t}={s}' for s, t in trees if s != t), '-S', f, '-o', '-'], d if os.path.isdir(d) else os.path.dirname(f)


def unit(job):
    e, cc, img, extra = job
    if e['file'].endswith(('.S', '.s', '.asm')):
        return e['file'], 'not compiled', {'why': 'assembly source'}
    text, t = [], []
    for which, trees in (('source', [(a, a) for a, _ in img]), ('image', img)):
        c, d = command(e, cc, trees)
        t0 = time.time()
        r = subprocess.run([*c, *extra], cwd=d, capture_output=True, text=True, errors='replace')
        t.append(round(time.time() - t0, 2))
        if r.returncode:
            return e['file'], f'{which} does not compile', {'error': [l for l in r.stderr.split('\n') if 'error' in l][:3]}
        text.append(r.stdout)
    t0 = time.time()
    v, info = compare(*text, MOVED)
    info['seconds'] = [*t, round(time.time() - t0, 2)]
    return e['file'], v, info


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument('--db', required=True, help='compile_commands.json of the source')
    ap.add_argument('--tree', action='append', required=True, metavar='SOURCE=IMAGE', help='a directory of the source and the one that holds its image; repeatable')
    ap.add_argument('--summary', required=True, help='the file `slip migrate run --summary` wrote')
    ap.add_argument('--units', required=True, help='the output of `slip units --fields` for the plan of that run')
    ap.add_argument('--cc', help='the compiler; default: the one each command names')
    ap.add_argument('--gcc-install-dir', metavar='DIR', help='the GCC installation whose libstdc++ is read, for example /usr/lib/gcc/x86_64-linux-gnu/13; '
                    'handed to clang, checked for g++')
    ap.add_argument('--flag', action='append', default=[], help='one more flag for both compiles; repeatable')
    ap.add_argument('--only', action='append', default=[], help='units whose path contains this; repeatable')
    ap.add_argument('--jobs', type=int, default=4)
    ap.add_argument('--out', help='write all details here (JSON)')
    a = ap.parse_args()
    db = [e for e in json.load(open(a.db)) if not a.only or any(x in e['file'] for x in a.only)]
    for cc in sorted({a.cc} if a.cc else {(e.get('arguments') or shlex.split(e['command']))[0] for e in db}):
        r = subprocess.run([cc, '-v', '-E', '-x', 'c++', '/dev/null', *(['--gcc-install-dir=' + a.gcc_install_dir] if a.gcc_install_dir and 'clang' in cc else [])],
                           capture_output=True, text=True)
        used = [os.path.realpath(l.strip()) for l in r.stderr.split('\n') if re.match(r' /.*/c\+\+/\d+$', l)]
        print('compiler', cc, 'libstdc++', *used[:1])
        if a.gcc_install_dir and 'clang' not in cc:
            own = os.path.realpath(subprocess.run([cc, '-print-libgcc-file-name'], capture_output=True, text=True).stdout.strip())
            if os.path.dirname(own) != os.path.realpath(a.gcc_install_dir):
                sys.exit(f'{cc} belongs to {os.path.dirname(own)}, not to {a.gcc_install_dir}')
    if a.gcc_install_dir and (not a.cc or 'clang' in a.cc):
        a.flag = ['--gcc-install-dir=' + a.gcc_install_dir, *a.flag]
    global MOVED
    MOVED = Moved(a.summary, a.units)
    print(f'moved: {len(MOVED.names) - len(MOVED.stay)} names, staying or mixed: {len(MOVED.stay)}, units of the run without a line in --units: {MOVED.missing}')
    if MOVED.missing:  # a staying overload that is not listed would read as moved with its siblings, and a wrong call as equal
        sys.exit('the unit list does not belong to this run or is not complete')
    img = [tuple(os.path.abspath(x) for x in t.split('=', 1)) for t in a.tree]
    db = [(e, a.cc, img, a.flag) for e in db]
    with ProcessPoolExecutor(a.jobs) as ex:
        rows = list(ex.map(unit, db))
    for f, v, i in rows:
        print(v, f, *([f"first: {i['first']}"] if 'first' in i else i.get('error', [])[:1] or [i['why']] if v not in ('equal',) else []), sep='\t')
    texts = Counter()
    for _, _, i in rows:
        for t, u, n in i.get('changed_texts', ()):
            texts[(t, u)] += n
    print(dict(Counter(v for _, v, _ in rows)), 'entities:', sum(i.get('entities', 0) for _, _, i in rows), 'changed strings:', len(texts))
    s = [i['seconds'] for _, _, i in rows if 'seconds' in i]
    print('seconds: source', round(sum(x[0] for x in s)), 'image', round(sum(x[1] for x in s)), 'comparison', round(sum(x[2] for x in s), 1))
    if a.out:
        json.dump({'units': rows, 'changed_strings': [[*k, n] for k, n in texts.most_common()]}, open(a.out, 'w'), indent=1)
    return 0 if all(v in ('equal', 'not compiled') for _, v, _ in rows) else 1


if __name__ == '__main__':
    sys.exit(main())
