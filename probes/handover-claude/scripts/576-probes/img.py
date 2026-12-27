#!/usr/bin/env python3
"""img.py <slip> <out dir of run2.py> [case prefix]: every round's fold image that differs from the source: its text, clang, and verify's direct findings
(verified under each declaration the driver stored that has rules; the first round's declaration is the one the gate used)."""
import json,pathlib,shutil,subprocess,sys
slip,out=sys.argv[1],pathlib.Path(sys.argv[2])
def sh(a): p=subprocess.run([str(x) for x in a],capture_output=True,text=True); return p.returncode,p.stdout+p.stderr
def dump(p): return json.loads(sh([slip,'dump',p])[1])['sections']
for c in sorted(out.iterdir()):
    if len(sys.argv)>3 and not any(c.name.startswith(x) for x in sys.argv[3:]): continue
    ms=c/'migrate-store'
    if not ms.exists(): continue
    ed={p.stem:dump(p)['set'] for p in (ms/'edits').glob('*.edts')}
    dec=[(p,dump(p)['declared']) for p in (ms/'declared').glob('*.decl')]
    names={}
    for s in ed.values():
        for x in s['subjects']: names[x['id']]=x['display']
    ov=[(ed.get(d['edits'],{}).get('round',0),p,d) for p in (ms/'overlays').glob('*.ovly') for d in [dump(p)['overlay']]]
    for r,p,d in sorted(ov,key=lambda t:t[0]):
        ch=[f for f in d['files'] if f['pre']['content']!=f['post']['content']]
        if not ch: continue
        print(f'== {c.name} round {r}')
        post=c/f'post{r}'
        if post.exists(): shutil.rmtree(post)
        shutil.copytree(c/'src',post)
        for f in ch:
            t=(ms/'blobs'/f['post']['content']).read_text(); q=pathlib.Path(f['path']).relative_to(c/'src') if pathlib.Path(f['path']).is_absolute() and str(f['path']).startswith(str(c)) else pathlib.Path(f['path'].split('/src/',1)[1])
            (post/q).write_text(t); print(f'   {q}:'); [print('      ',l) for l in t.splitlines()]
        rc,o=sh(['clang++-19','-std=c++20','-fuse-ld=lld',f'-I{post}',*sorted(post.glob('*.cpp')),'-o',c/f'px{r}'])
        print('   clang:','runs='+str(subprocess.run([str(c/f'px{r}')]).returncode) if rc==0 else 'REJECTS '+'; '.join(l.split(str(post)+'/')[-1] for l in o.splitlines() if 'error' in l)[:300])
        for dp,dd in dec:
            if not dd['rules']: continue
            for run in sorted((ms/'runs').iterdir()):
                plan=run.name; rep=c/'img-report.json'
                if rep.exists(): rep.unlink()
                rc,o=sh([slip,'verify','--round','7','--findings','1000','-j','1','--plan',plan,'--overlay',p.stem,'--store',ms,'--declared',dp,'--report',rep])
                if not rep.exists(): print('   verify',rc,o[-300:]); continue
                R=json.loads(rep.read_text())
                print('   verify kept=',[names.get(k,k[:8]) for k in dd['kept']],'->',R['verdict'],{k:v for k,v in R['observers'].items() if v and k not in('plan','selected')})
                for g in R['findings']['groups']: print('      finding',g['kind'],g['name'],'field',g.get('field'),'cause',g.get('cause'),{k:(v['node'],v['line'],v['what'][:300]) for k,v in (g.get('where') or {}).items()} if g.get('where') else '')
                for g in R['spellings']['failed']: print('      failed spelling',g['file'].split('/')[-1],g['lo'],g['hi'],g['why'],g.get('name'),g.get('found'))
                for g in R['agreement']['stale']: print('      stale',g['main'].split('/')[-1],'direct',g['direct'],[e['name'] for e in g['entities']])
                for g in R['not_verified']: 
                    if g.get('message'): print('      message',g['message'][:300])
