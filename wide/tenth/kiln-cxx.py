#!/usr/bin/python3 -IS
"""kiln-cxx.py ARGS...: kiln++ in the place of the compiler of a build folder that was configured for g++ 13.

wide/ninth/kiln-cxx.py with two additions, so that one `make` is enough: a source of LLVM's own that kiln++ rejects at gnu++23 is
compiled again at gnu++20 (ninth pass: 69 files, clang 19 rejects them at C++23 too), logged with `std20`; and a source whose path
ends in one of KILN_GXX (a,b) is compiled by g++ 13 with the command as it is, logged with `gxx`.
KILN_CXX names the compiler, KILN_LOG a file that gets one JSON line for each call. Each call has at most 8 GB of address space.
"""
import fcntl, json, os, resource, subprocess, sys, time
given = sys.argv[1:]
src = given[-1] if '-c' in given else ''
a = ['-std=gnu++23' if x == '-std=c++23' else x for x in given if x != '-fno-lifetime-dse']
cxx = os.environ['KILN_CXX']
head = [cxx if cxx.endswith('++') else cxx + '++', '--gcc-install-dir=/usr/lib/gcc/x86_64-linux-gnu/13']
by_gxx = [x for x in os.environ.get('KILN_GXX', '').split(',') if x]
cap = 8 << 30


def run(c):
    t, u0 = time.time(), resource.getrusage(resource.RUSAGE_CHILDREN)
    r = subprocess.run(c, stderr=subprocess.PIPE, preexec_fn=lambda: resource.setrlimit(resource.RLIMIT_AS, (cap, cap)))
    e = r.stderr.decode(errors='replace')
    u = resource.getrusage(resource.RUSAGE_CHILDREN)
    first = next((l for l in e.split('\n') if any(w in l for w in ('error:', 'panicked', 'undefined', 'multiple definition', 'LLVM ERROR', 'memory'))), e.strip()[:300])
    g = {'out': a[a.index('-o') + 1] if '-o' in a else '', 'src': src, 'dir': os.getcwd(), 'rc': r.returncode, 's': round(time.time() - t, 2),
         'cpu': round(u.ru_utime + u.ru_stime - u0.ru_utime - u0.ru_stime, 2), 'mib': u.ru_maxrss // 1024, 'end': time.time()}
    if r.returncode:
        g.update(error=first, command=c)
    return r.returncode, e, g


if src and src.endswith(tuple(by_gxx)) and by_gxx:
    rc, e, g = run(['/usr/bin/g++-13'] + given)
    g['gxx'] = True
else:
    rc, e, g = run(head + a)
    if rc and src and '/src/llvm/' in src and '-std=gnu++23' in a:
        at23 = g['error']
        rc, e, g = run(head + ['-std=gnu++20' if x == '-std=gnu++23' else x for x in a])
        g.update(std20=True, at23=at23)
sys.stderr.write(e)
with open(os.environ['KILN_LOG'], 'a') as f:
    fcntl.flock(f, fcntl.LOCK_EX)
    f.write(json.dumps(g) + '\n')
sys.exit(rc if rc >= 0 else 128 - rc)
