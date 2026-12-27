#!/usr/bin/env python3
"""run.py <label> <table module> [-m engine,ladders,ordinary] [-s 17,20,23] [-b main,609] [-r regex] [-j n]
A program is dict(files={name:text}, units=[...], lib=text or None, flags=[...]). dep/ is read-only; lib.cpp is a library built from
the source image (before the move), linked as archive (.a) and as object (.o). Values are exit codes. When a mode publishes nothing,
the plain rename legacy->acme of the owned files (the HAND image) is built and given to `slip verify`."""
import json,os,re,shutil,subprocess,sys,importlib,argparse,difflib
from concurrent.futures import ThreadPoolExecutor
A=argparse.ArgumentParser(); A.add_argument('label'); A.add_argument('mod'); A.add_argument('-m',default='engine,ladders,ordinary'); A.add_argument('-s',default='20'); A.add_argument('-b',default='main'); A.add_argument('-r',default='.'); A.add_argument('-j',type=int,default=8); A.add_argument('-o',default='none',help='unrelated movers: none, one (in the last unit), own (in a unit of their own), both (own unit, and the colliding unit reads their header too)'); A=A.parse_args()
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__))); P=importlib.import_module(A.mod).P
W='$BUILD/755-scratch/dense/'+A.label; os.makedirs(W,exist_ok=True)
SLIP={'main':'$BUILD/764-scratch/slip-main-daaebf90b6','609':'$BUILD/target/609j/release/slip','463':'$BUILD/760-scratch/slip-463m-9de1bde4b1','477':'$BUILD/target/726/release/slip','hold':'$BUILD/755-scratch/slip-hold5','s7':'$BUILD/755-scratch/slip-s7-e0c801eed1','look':'$BUILD/755-scratch/slip-look-e9cfdbb22d','off':'$BUILD/755-scratch/slip-lookoff'}
M={'ordinary':[],'ladders':['--site-ladders','--judge-rounds','20'],'engine':['--judged-control','--judge-rounds','40']}
CC=['clang++-19','g++-13','g++-14']
ENV={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','JOBSERVER_FIFO','SLIP_JOBSERVER_FIFO')}; ENV['SLIP_HARNESS']='1'
def call(*a,**k): return subprocess.run([str(x) for x in a],capture_output=True,text=True,errors='replace',**k)
def why(e):
    if 'multiple definition' in e: return 'DUPLICATE'
    if 'undefined reference' in e: return 'nolink'
    m=re.search(r'error: (.*)',e); return 'nocompile('+(m[1][:70] if m else '?')+')'
def values(d,src,p,std,r):
    """per compiler: the value, or archive/object if they differ"""
    o={}
    for c in CC:
        fl=['-std=c++'+std,'-w',*p.get('flags',[])]; vs=[]
        x=f'{d}/../x-{os.path.basename(d)}-{c}'
        kinds=['']
        if p.get('lib'):
            q=call(c,*fl,'-I'+src,'-c',r+'/lib.cpp','-o',x+'.o')
            if q.returncode: o[c]='LIB '+why(q.stderr); continue
            if os.path.exists(x+'.a'): os.remove(x+'.a')
            call('ar','rcs',x+'.a',x+'.o'); kinds=[x+'.a',x+'.o']
        for l in kinds:
            q=call(c,*fl,'-I'+d,*[f'{d}/{u}' for u in p.get('units',['m.cpp'])],*([l] if l else []),'-o',x)
            vs.append(str(call(x).returncode) if q.returncode==0 else why(q.stderr))
        o[c]=vs[0] if len(set(vs))==1 else 'a:%s/o:%s'%tuple(vs)
    return o
def sh(o): 
    v=list(o.values()); return v[0] if len(set(v))==1 else ' '.join(f"{k.replace('clang++-','c').replace('g++-','g')}={x}" for k,x in o.items())
def groups(f):
    if not os.path.exists(f): return []
    return [f"{g.get('kind')} {g.get('name')}"+(f" .{g['field']}" if g.get('field') else '')+(f" cause={g['cause']}" if g.get('cause') else '') for g in json.load(open(f)).get('findings',{}).get('groups',[])]
def verify(slip,r,std,src,args,rule=None,post=None,overlay=None):
    a=call(slip,'parse','-j','1','--db',r+'/db.json','--store',r+'/vst','--owned',src,'--readonly',src+'/dep',env=ENV)
    plan=next((l[5:].strip() for l in a.stdout.splitlines() if l.startswith('plan ')),None)
    if not plan: return 'PARSE '+(a.stdout+a.stderr)[-200:],[]
    open(r+'/rule.txt','w').write('relocate legacy => :: acme\nenumerate\n')
    b=call(slip,'declare','-j','1','--plan',plan,'--from',r+'/rule.txt','--out',r+'/rules.out','--store',r+'/vst','--owned',src,'--readonly',src+'/dep','--root',src,'--post',post,env=ENV)
    if b.returncode: return 'DECLARE '+(b.stdout+b.stderr).strip()[-300:],[]
    if os.path.exists(r+'/rep.json'): os.remove(r+'/rep.json')
    c=call(slip,'verify','-j','1','--plan',plan,'--declared',r+'/rules.out','--root',src,'--post',post,'--store',r+'/vst','--report',r+'/rep.json',env=ENV)
    if not os.path.exists(r+'/rep.json'): return 'NOREPORT '+(c.stdout+c.stderr)[-300:].replace('\n',' '),[]
    v=json.load(open(r+'/rep.json')); f=groups(r+'/rep.json')
    if not f and v['verdict']!='verified': f=[l[:200] for l in (c.stdout+c.stderr).splitlines() if re.search('error|cause|never',l)][:4]
    return v['verdict']+(' by outcome' if v.get('observers',{}).get('verified_by_outcome') else ''),f
OTHER='#pragma once\nnamespace legacy {\nstruct Zed { int v = 1; };\ninline int zed() { return Zed().v; }\n}\n'
def with_other(p,o):
    if o=='none': return p
    f=dict(p['files']); f['other.h']=OTHER; u=list(p.get('units',['m.cpp'])); x='#include "other.h"\nint use_other() { return legacy::zed(); }\n'
    if o in('own','both'): f['o.cpp']=x; u.append('o.cpp')
    if o=='both': f[[v for v in u if v!='o.cpp'][-1]]='#include "other.h"\n'+f[[v for v in u if v!='o.cpp'][-1]]
    if o=='one': f[u[-1]]+=x
    return dict(p,files=f,units=u)
def judged(q):
    return ' judge['+'; '.join('sites %s refuted %s, readers with no site %s'%(x.get('sites_by_class') or 0,x.get('m4.rq.judge.refuted'),x.get('judge_unattributed')) for x in q.get('judge_passes',[]))+']' if q.get('judge_passes') else ''
def one(t):
    n,std,b,m,o=t; p=with_other(P[n],o); slip=SLIP[b]; r=f"{W}/{re.sub(r'[^A-Za-z0-9]+','-',n)}{sum(ord(c)*(i+1) for i,c in enumerate(n))%997}-{std}-{b}-{m}"+('' if o=='none' else '-'+o)
    if os.path.exists(r): shutil.rmtree(r)
    s=r+'/src'; os.makedirs(s+'/dep')
    for f,x in p['files'].items(): os.makedirs(os.path.dirname(f'{s}/{f}'),exist_ok=True); open(f'{s}/{f}','w').write(x)
    if p.get('lib'): open(r+'/lib.cpp','w').write(p['lib'])
    units=p.get('units',['m.cpp'])
    json.dump([{'directory':s,'file':f'{s}/{u}','arguments':['clang++-19','-std=c++'+std,'-I'+s,*p.get('flags',[]),'-c',f'{s}/{u}']} for u in units],open(r+'/db.json','w'))
    if p.get('policy'): open(r+'/pol','w').write(''.join(f'stay legacy::{x}\n' for x in p['policy']))
    before=values(s,s,p,std,r)
    call(slip,'migrate','run','--from','legacy','--to','acme','-j','1','--closed-world',*M[m],'--db',r+'/db.json','--owned',s,'--readonly',s+'/dep','--store',r+'/st','--summary',r+'/q','--relative-to',s,'--patch',r+'/p',*(['--policy',r+'/pol'] if p.get('policy') else []),'--declared',r+'/d.decl',env=ENV)
    q=json.load(open(r+'/q')) if os.path.exists(r+'/q') else {}
    st=q.get('stop_reason','NO SUMMARY'); mv=len(q.get('sides',{}).get('movers',[])); sy=len(q.get('sides',{}).get('stayers',[])); by=q.get('stayer_census',{}).get('by_rule',{})
    ab=[k for k in ('refutations','judge_unattributed_observers') if q.get(k)]
    out=f'{n:34} {std} {b:4} {m:8} {st:14} mv{mv}/st{sy} '
    if o!='none':
        k=sum(x['name'] in('legacy::Zed','legacy::zed()') for x in q.get('stayer_census',{}).get('rows',[])) if os.path.exists(r+'/p') and os.path.getsize(r+'/p') else 2; out+=f'{o}: unrelated {2-k}/2, the rest {max(mv-(2-k),0)}/{mv+sy-2} '
    if os.path.exists(r+'/p') and os.path.getsize(r+'/p'):
        i=r+'/img'; shutil.copytree(s,i); assert call('patch','-s','-p0','-i',r+'/p',cwd=i).returncode==0
        after=values(i,s,p,std,r); keep=''.join(open(f'{i}/{f}').read() for f in p['files'] if not f.startswith('dep/'))
        left=sorted(set(re.findall(r'namespace legacy\b',keep))); bad=[c for c in CC if after[c]!=before[c]]
        out+=f"PUBLISHED {'WRONG' if bad else 'same '} {sh(before)} -> {sh(after)}"+(f" [stays: {by}]" if left else ' [all moved]')
    else: out+=f'nothing    {sh(before)}'+(judged(q) if m=='engine' else '')
    if o!='none':
        out+='\n        images %s kept_lookups %s stays %s'%(q.get('images_tested') or len(q.get('judge_passes',[])),q.get('kept_lookups'),[(x.get('name'),x.get('rule')) for x in q.get('stayer_census',{}).get('rows',[])])
        if not os.environ.get('KEEP'): shutil.rmtree(r+'/st',ignore_errors=True)
        return out
    # the plain rename by hand
    i=r+'/hand'; shutil.copytree(s,i)
    for f in p['files']:
        if not f.startswith('dep/'): x=open(f'{i}/{f}').read(); open(f'{i}/{f}','w').write(re.sub(r'\blegacy\b','acme',x))
    v,f=verify(slip,r,std,s,p,post=i); hv=values(i,s,p,std,r)
    out+=f"\n{'':37}  hand {sh(before)} -> {sh(hv)}: {v}"+(''.join('\n'+' '*44+x[:200] for x in f[:6]))
    if not os.environ.get('KEEP'): shutil.rmtree(r+'/st',ignore_errors=True)
    shutil.rmtree(r+'/vst',ignore_errors=True)
    return out
T=[(n,s,b,m,o) for n in P if re.search(A.r,n) for s in A.s.split(',') if not(P[n].get('min') and int(s)<P[n]['min']) for b in A.b.split(',') for m in A.m.split(',') for o in A.o.split(',')]
def safe(t):
    try: return one(t)
    except Exception as e: return f'RUNNER {t} {e!r}'
with ThreadPoolExecutor(A.j) as ex:
    for x in ex.map(safe,T): print(x,flush=True)
