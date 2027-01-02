#!/usr/bin/python3 -IS
"""kiln-cxx.py ARGS...: kiln++ in the place of the compiler of a build folder that was configured for g++ 13.

KILN_CXX names the compiler, KILN_LOG a file that gets one JSON line for each call (output, source, exit, seconds, peak of the
compiler or of the largest program it waited for, the first error line, and for a failure the command). Three changes to the
command, the ones the run's own database has beside the build folder's: libstdc++ 13 is named, `-std=c++23` is `-std=gnu++23`,
`-fno-lifetime-dse` is left out. Each call has at most 8 GB of address space.
"""
import fcntl, json, os, resource, subprocess, sys, time
a = [x for x in sys.argv[1:] if x != '-fno-lifetime-dse']
a = ['-std=gnu++23' if x == '-std=c++23' else x for x in a]
# The name decides whether the C++ library is linked: a path that was resolved to `kiln` gets its `++` back.
cxx = os.environ['KILN_CXX']
c = [cxx if cxx.endswith('++') else cxx + '++', '--gcc-install-dir=/usr/lib/gcc/x86_64-linux-gnu/13'] + a
cap = 8 << 30
t = time.time()
r = subprocess.run(c, stderr=subprocess.PIPE, preexec_fn=lambda: resource.setrlimit(resource.RLIMIT_AS, (cap, cap)))
e = r.stderr.decode(errors='replace')
sys.stderr.write(e)
first = next((l for l in e.split('\n') if any(w in l for w in ('error:', 'panicked', 'undefined', 'multiple definition', 'LLVM ERROR', 'memory'))), e.strip()[:300])
u = resource.getrusage(resource.RUSAGE_CHILDREN)
g = {'out': a[a.index('-o') + 1] if '-o' in a else '', 'src': a[-1] if '-c' in a else '', 'dir': os.getcwd(), 'rc': r.returncode,
     's': round(time.time() - t, 2), 'cpu': round(u.ru_utime + u.ru_stime, 2), 'mib': u.ru_maxrss // 1024, 'end': time.time()}
if r.returncode:
    g.update(error=first, command=c)
with open(os.environ['KILN_LOG'], 'a') as f:
    fcntl.flock(f, fcntl.LOCK_EX)
    f.write(json.dumps(g) + '\n')
sys.exit(r.returncode if r.returncode >= 0 else 128 - r.returncode)
