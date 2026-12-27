#!/usr/bin/env python3
"""rows.py <slip> <std> <A|B|C>...: verify (own process) on the image main published in ordinary mode"""
import json,os,pathlib,shutil,subprocess,sys
slip,std=sys.argv[1:3]
for n in sys.argv[3:]:
    w=pathlib.Path(f'$BUILD/613-scratch/decl4/w/{std}-{n}-ordinary'); r=pathlib.Path(f'$BUILD/613-scratch/decl4/v/{std}-{n}'); shutil.rmtree(r,ignore_errors=True)
    for d,s in(('pre','src'),('post','img/src')):
        (r/d/'dep').mkdir(parents=True); shutil.copytree(w/s,r/d/'src'); shutil.copy(w/'dep/dep.h',r/d/'dep/dep.h')
    (r/'rule.txt').write_text('relocate llvm => :: mason\n')
    (r/'cdb.json').write_text(json.dumps([{'directory':str(r/'pre'),'file':'src/m.cpp','command':f'clang++-19 -std={std} -Idep -c src/m.cpp'}]))
    sh=lambda *a: subprocess.run([slip,*map(str,a)],capture_output=True,text=True,cwd=r)
    a=sh('parse','-j','1','--db','cdb.json','--store','store','--owned','pre/src'); plan=next((l[5:].strip() for l in a.stdout.splitlines() if l.startswith('plan ')),'none')
    b=sh('declare','-j','1','--plan',plan,'--from','rule.txt','--out','rules.out','--store','store','--owned','pre/src','--root','pre','--post','post')
    c=sh('verify','-j','1','--plan',plan,'--declared','rules.out','--root','pre','--post','post','--store','store','--report','rep.json')
    v=json.loads((r/'rep.json').read_text()) if (r/'rep.json').exists() else {}
    print(f"{std} {n} exit={c.returncode} {v.get('verdict',(a.stderr+b.stderr+c.stdout+c.stderr)[-300:])} by_outcome={v.get('observers',{}).get('verified_by_outcome')}",[f"{g.get('kind')} {g.get('name')}" for g in v.get('findings',{}).get('groups',[])])
    shutil.rmtree(r/'store',ignore_errors=True)
