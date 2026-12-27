# each rejected unit with g++-13, its own command (-fno-lifetime-dse back), -fsyntax-only
import json,subprocess,os
from concurrent.futures import ThreadPoolExecutor
bad=['$BUILD/corpus13g/llvm/src/'+l.split('|')[0].split()[2] for l in open('$BUILD/755-scratch/parsebad.txt') if '|' in l]
o={}
for e in json.load(open('$BUILD/corpus13g/llvm$BUILD/compile_commands.json')):
    f=os.path.normpath(os.path.join(e['directory'],e['file']))
    if f in bad: o[f]=e
def f(p):
    e=o[p]; r=subprocess.run(e['command']+' -fsyntax-only',shell=True,cwd=e['directory'],capture_output=True,text=True); return p,r.returncode,r.stderr[:200]
with ThreadPoolExecutor(4) as x:
    for p,r,s in x.map(f,bad): print(r,p.split('/src/')[1],s, '-fno-lifetime-dse' in o[p]['command'])
