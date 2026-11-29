import json, os, shutil
def directives(case):
    d = {}
    for line in open(os.path.join(case, 'test.txt')):
        line = line.rstrip('\n')
        if not line or line.startswith('#') or ':' not in line: continue
        k, v = line.split(':', 1); d.setdefault(k.strip(), []).append(v.strip())
    return d
def tree(case, which, out):
    d = os.path.join(out, os.path.basename(case), which)
    if os.path.exists(d): shutil.rmtree(d)
    shutil.copytree(os.path.join(case, 'pre'), d)
    if which == 'post' and os.path.isdir(os.path.join(case, 'post')):
        for root, _, files in os.walk(os.path.join(case, 'post')):
            for f in files:
                src = os.path.join(root, f)
                rel = os.path.relpath(src, os.path.join(case, 'post'))
                os.makedirs(os.path.dirname(os.path.join(d, rel)), exist_ok=True)
                shutil.copy(src, os.path.join(d, rel))
    return d
def cmds(case, root):
    cdb = os.path.join(case, 'cdb.json')
    if os.path.exists(cdb):
        j = json.load(open(cdb))
        return [[a.replace('@ROOT@', root) for a in e['arguments'][1:] if a != '-c'] for e in j]
    dv = directives(case)
    std = dv.get('std', ['c++20'])[0]
    args = (dv.get('args', [''])[0]).split()
    tus = dv.get('tu')
    if not tus:
        tus = []
        for r, _, fs in os.walk(root):
            for f in fs:
                p = os.path.relpath(os.path.join(r, f), root)
                if p.endswith('.cpp') and not p.startswith('dep/'): tus.append(p)
        tus.sort()
    return [['-std=' + std] + args + ['-I'+root, '-I'+root+'/dep', os.path.join(root, t)] for t in tus]
