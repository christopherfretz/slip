# cut-commands.py <BUILD> <out.json>: the commands of the `support` closure (targets SupportTests and LLVMCore with
# everything they depend on, by CMake's codemodel), as `slip` gets them.
import glob, json, os, shlex, sys

build, out = sys.argv[1:3]
reply = build + '/.cmake/api/v1/reply/'
index = json.load(open(sorted(glob.glob(reply + 'index-*.json'))[-1]))
model = json.load(open(reply + [o for o in index['objects'] if o['kind'] == 'codemodel'][0]['jsonFile']))
targets = {t['id']: json.load(open(reply + t['jsonFile'])) for t in model['configurations'][0]['targets']}
top = model['paths']['source']
units = set()
for root in ('SupportTests', 'LLVMCore'):
    todo, seen = [i for i, t in targets.items() if t['name'] == root], set()
    while todo:
        i = todo.pop()
        if i in seen:
            continue
        seen.add(i)
        todo += [d['id'] for d in targets[i].get('dependencies', [])]
    for i in seen:
        for s in targets[i].get('sources', []):
            if 'compileGroupIndex' in s:
                units.add(os.path.normpath(os.path.join(top, s['path'])))
cut = []
for e in json.load(open(build + '/compile_commands.json')):
    if os.path.normpath(os.path.join(e['directory'], e['file'])) not in units:
        continue
    words = shlex.split(e.pop('command')) if 'command' in e else e['arguments']
    words = [w for w in words if w != '-fno-lifetime-dse']
    words.insert(1, '--gcc-install-dir=/usr/lib/gcc/x86_64-linux-gnu/13')
    e['arguments'] = words
    cut.append(e)
print(len(cut), 'commands')
json.dump(cut, open(out, 'w'), indent=0)
