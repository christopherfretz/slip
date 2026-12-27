"""image.py OUT TO : the changed files of every image of the run (an overlay of the store) below TO/<n>, n in the order of time;
prints for each image: changed files, and what became of the `using namespace clang...;` lines of the owned files.
A plain text count of lines, comments not told apart: `kept` the line is as before and no directive was added after it, `retargeted`
the line itself names llvm now, `paired` the line is kept and a directive for llvm follows it."""
import collections, glob, json, os, re, subprocess, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import SLIP, TREE
out, to = sys.argv[1:3]
U = re.compile(rb'using\s+namespace\s+(?:::\s*)?(clang|llvm)\b([^;]*);')
def directives(b): return [(m[1], re.sub(rb'\s', b'', m[2])) for m in U.finditer(b)]
def blob(h): return open(f'{out}/store/blobs/{h}', 'rb').read()
env = dict(os.environ, SLIP_HARNESS='1')
for n, p in enumerate(sorted(glob.glob(out + '/store/overlays/*.ovly'), key=os.path.getmtime), 1):
    o = json.loads(subprocess.check_output([SLIP, 'dump', p], env=env))['sections']['overlay']; c = collections.Counter(); changed = 0; added = []
    for f in o['files']:
        rel = os.path.relpath(f['path'], TREE); b = open(f['path'], 'rb').read()
        a = b if f['pre']['content'] == f['post']['content'] else blob(f['post']['content'])
        if a != b:
            changed += 1; q = f'{to}/{n}/{rel}'; os.makedirs(os.path.dirname(q), exist_ok=True); open(q, 'wb').write(a)
        x, y = directives(b), directives(a); i = 0
        for ns, rest in x:
            if ns != b'clang': c['llvm before'] += 1; i += 1; continue
            if i >= len(y): c['?'] += 1; continue
            if y[i][0] == b'llvm': c['retargeted'] += 1; i += 1
            elif i + 1 < len(y) and y[i + 1] == (b'llvm', rest) and len(y) > len(x): c['paired'] += 1; i += 2
            else: c['kept'] += 1; i += 1
        if i < len(y): c['others added'] += len(y) - i
    print(n, os.path.basename(p)[:12], 'changed files', changed, dict(c))
