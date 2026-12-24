"""usage: python3 run.py <slip binary> <output directory> <module> [part of a case name ...]
<module>: forms, values, using_left, friend_only, more_lines, cause. Environment: J (cases at once, 2),
DEPS ("closed opens"), STDS ("17 20 23"). The results also go to <output directory>/<module>.json."""
import json,os,pathlib,shutil,subprocess,sys,importlib
from concurrent.futures import ThreadPoolExecutor
sys.path.insert(0,str(pathlib.Path(__file__).resolve().parent))
SLIP,W=(pathlib.Path(p).resolve() for p in sys.argv[1:3]); W.mkdir(parents=True,exist_ok=True)
CC=['clang++-19','g++-13','g++-14']
def sh(a,cwd): return subprocess.run(['nice','-n','19',*map(str,a)],capture_output=True,text=True,cwd=cwd,errors='replace')
def tree(d,dep,img):
    (d/'dep').mkdir(parents=True); (d/'dep/dep.h').write_text('#pragma once\n'+dep)
    ex=img[3] if len(img)>3 else {}
    (d/'s.h').write_text('#pragma once\n#include "dep/dep.h"\n'+img[0]); (d/'a.cpp').write_text(img[1]); (d/'b.cpp').write_text(img[2])
    for n,t in ex.items(): (d/n).write_text(t)
def build(d,cc,std):
    x=f'x-{cc}-{std}'; c=sh([cc,'-w',f'-std=c++{std}','a.cpp','b.cpp','-o',x],d)
    if c.returncode: return 'ERR '+next((l.split('error: ')[-1][:150] for l in c.stderr.splitlines() if 'error: ' in l or 'undefined' in l),c.stderr[-150:])
    r=str(sh(['./'+x],d).returncode); (d/x).unlink(); return r
def verify(r,std,label_dir,stay,extra):
    cdb=r/f'cdb{std}.json'; cdb.write_text(json.dumps([{'directory':str(r/'pre'),'file':f,'command':f'clang++-19 -std=c++{std} -I. -c {f}'} for f in ('a.cpp','b.cpp')]))
    st=r/f'store{std}'; own=['--owned','pre','--readonly','pre/dep']
    a=sh([SLIP,'parse','-j','1','--db',cdb,'--store',st,*own],r); plan=next((l[5:].strip() for l in a.stdout.splitlines() if l.startswith('plan ')),None)
    if not plan: return ('PARSE '+(a.stdout+a.stderr)[-250:],[])
    (r/'rule.txt').write_text('relocate legacy => :: acme\n'+''.join(f'stayer {s}\n' for s in stay)+extra)
    b=sh([SLIP,'declare','-j','1','--plan',plan,'--from','rule.txt','--out',f'd{std}','--store',st,*own,'--root','pre','--post',label_dir],r)
    if b.returncode: return ('DECLARE '+(b.stdout+b.stderr)[-300:].replace('\n',' '),[])
    rep=r/f'{label_dir}-{std}.json'
    if rep.exists(): rep.unlink()
    c=sh([SLIP,'verify','-j','1','--findings','100','--plan',plan,'--declared',f'd{std}','--root','pre','--post',label_dir,'--store',st,'--report',rep],r)
    if not rep.exists(): return ('NOREPORT '+(c.stdout+c.stderr)[-300:],[])
    v=json.loads(rep.read_text()); f=[f"{g.get('kind')} {g.get('name')}"+(f" [{g['cause']}]" if g.get('cause') else '')+(f" field={g['field']}" if g.get('field') else '') for g in v.get('findings',{}).get('groups',[])]
    f+=['stale '+e['name'] for s in v.get('agreement',{}).get('stale',[]) for e in s.get('entities',[])]
    o={k:x for k,x in v.get('observers',{}).items() if x and k in('verified_by_outcome','mismatch','unverifiable','diagnosed','rejected','failed')}
    if v['verdict']!='verified' and not f: f=[l[:220] for l in (c.stdout+c.stderr).splitlines() if any(w in l for w in('error','unverif','cause','reject'))][:4]
    return (v['verdict']+(' (outcome '+v['outcome_verdict']+')' if v.get('outcome_verdict') else '')+(' '+json.dumps(o) if o else ''),f)
def one(a):
    mod,n,c,dk=a; r=W/'out'/mod/(''.join(ch if ch.isalnum() else '_' for ch in n)+'-'+dk)
    if r.exists(): shutil.rmtree(r)
    dep=c['dep']+((c['dep1'] or 'namespace acme { struct Dep { int d; }; }\n') if dk=='opens' else '')
    stds=[s for s in (17,20,23) if s>=c['std'] and str(s) in os.environ.get('STDS','17 20 23').split()]; tree(r/'pre',dep,c['pre']); R=dict(name=n,dep=dk,pre={},posts={})
    for cc in CC:
        for s in stds: R['pre'][f'{cc} {s}']=build(r/'pre',cc,s)
    for i,(l,img) in enumerate(c['posts'].items()):
        d=f'post{i}'; tree(r/d,dep,img); b={f'{cc} {s}':build(r/d,cc,s) for cc in CC for s in stds}
        v={}
        if any(not b[f'clang++-19 {s}'].startswith('ERR') for s in stds):
            for s in stds: v[s]=verify(r,s,d,c['stay'],c.get('extra',''))
        R['posts'][l]=dict(build=b,verify=v)
    for s in stds: shutil.rmtree(r/f'store{s}',ignore_errors=True)
    return R
def squeeze(m):
    g={}
    for k,v in m.items(): g.setdefault(v,[]).append(k)
    return ' | '.join(v if len(g)==1 else f'{v}  <{", ".join(ks)}>' for v,ks in g.items())
if __name__=='__main__':
    mod=sys.argv[3]; C=importlib.import_module(mod).C; pick=sys.argv[4:]
    jobs=[(mod,n,c,d) for n,c in C.items() if not pick or any(p in n for p in pick) for d in os.environ.get('DEPS','closed opens').split()]
    rs=[]
    with ThreadPoolExecutor(int(os.environ.get('J','2'))) as ex:
        for R in ex.map(one,jobs):
            rs.append(R); print(f"== {R['name']} [{R['dep']}]\n   pre  {squeeze(R['pre'])}")
            for l,p in R['posts'].items():
                print(f"   -> {l}\n      build  {squeeze(p['build'])}")
                vs={k:(x[0]+(' :: '+'; '.join(x[1][:6]) if x[1] else '')) for k,x in p['verify'].items()}
                if vs: print('      verify',squeeze({str(k):v for k,v in vs.items()}),flush=True)
    if not pick: (W/f'{mod}.json').write_text(json.dumps(rs,indent=1))
