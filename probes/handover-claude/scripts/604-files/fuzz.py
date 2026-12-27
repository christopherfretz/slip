#!/usr/bin/env python3
# fuzz.py <seed0> <n> <bin:label:env>...   compares ladder results of binaries
import sys,os,json,random,re,subprocess,shutil,pathlib,concurrent.futures as cf
R=pathlib.Path('$BUILD/604-scratch/fz')
KINDS={ # fwd , def, use value 1
 'struct':('struct {n};','struct {n} {{ int v = 1; }};','llvm::{n}().v'),
 'tmpl':('template <class T> struct {n};','template <class T> struct {n} {{ int v = 2; }}; template <class T> struct {n}<const T> {{ int v = 1; }};','llvm::{n}<const int>().v'),
 'spec':('template <class T> struct {n};','template <class T> struct {n} {{ int v = 2; }}; template <> struct {n}<int> {{ int v = 1; }};','llvm::{n}<int>().v'),
 'enum':('enum class {n} : int;','enum class {n} : int {{ A = 1 }};','int(llvm::{n}::A)'),
 'func':('int {n}();','inline int {n}() {{ return 1; }}','llvm::{n}()'),
}
def gen(seed):
    r=random.Random(seed); ents=[(f'E{i}',r.choice(list(KINDS))) for i in range(r.randint(4,7))]
    files={}; hdr={}
    # definitions: each entity in one of 2 headers
    for h in ('a','b'): hdr[h]=[]
    for e in ents: hdr[r.choice('ab')].append(e)
    mac=[0]
    def group(items,which,pre):
        # items emitted plainly or in macros of 2
        out=[];i=0
        while i<len(items):
            g=items[i:i+2] if r.random()<0.5 else items[i:i+1]; i+=len(g)
            if len(g)==2:
                mac[0]+=1; nm=f'G{mac[0]}'
                body=' '.join(KINDS[k][which].format(n=p) for (n,k),p in zip(g,'XY'))
                pre.append(f'#define {nm}(X, Y) {body}'); out.append(f'{nm}({g[0][0]}/*@{g[0][0]}*/, {g[1][0]}/*@{g[1][0]}*/)')
            else:
                n,k=g[0]; out.append(KINDS[k][which].format(n=n).replace(n,f'{n}/*@{n}*/',1))
        return out
    def ns(lines):
        t='';k=0
        while k<len(lines):
            j=r.randint(1,len(lines)); t+='namespace llvm {\n'+'\n'.join(lines[k:k+j])+'\n}\n'; k+=j
        return t
    for h in hdr:
        pre=[]; l=group(hdr[h],1,pre); files[h+'.h']='#pragma once\n'+'\n'.join(pre)+'\n'+ns(l)
    dep='namespace llvm {\ntemplate <class T> int pick(T) { return 0; }\ninline int pick(int) { return 0; }\n}\ntemplate <class T> int call(T t) { return llvm::pick(t); }\n'
    us=[]
    for c in range(3):
        fw=r.sample(ents,r.randint(1,len(ents))) if r.random()<0.8 else []
        pre=[]; l=group(fw,0,pre); inc=[h for h in ('a','b') if r.random()<0.6]
        if c==0: inc=['a','b']
        know={e for h in inc for e in hdr[h]}
        uses=[KINDS[k][2].format(n=n)+' - 1' for n,k in sorted(know) if r.random()<0.7]
        body='\n'.join(pre)+'\n'
        incs=''.join(f'#include "{h}.h"\n' for h in inc)
        f=ns(l)
        t=body+(f+incs if r.random()<0.5 else incs+f)+(dep if r.random()<0.6 else '')
        name='main' if c==0 else f'u{c}'
        t+=f'int {name}() {{ return '+(' + '.join(uses) or '0')+(' + u1() + u2()' if c==0 else '')+'; }\n'
        if c==0: t='int u1(); int u2();\n'+t
        files[f'c{c}.cpp']=t
    st=r.sample(ents,r.randint(1,2)); pol=''.join(f'stay llvm::{n}\n' for n,k in st)
    return pol,files,dict(ents)
def sh(cmd,cwd,env=None): return subprocess.run(cmd,cwd=cwd,capture_output=True,text=True,env={**os.environ,**(env or {})})
def sides(text):
    out={}; stack=[]
    for m in re.finditer(r'namespace (\w+) \{|\{|\}|/\*@(\w+)\*/',text):
        s=m.group(0)
        if s[0]=='n': stack.append(m.group(1))
        elif s=='{': stack.append(None)
        elif s=='}': stack and stack.pop()
        else:
            q=[x for x in stack if x]; out.setdefault(m.group(2),set()).add(q[0] if q else '-')
    return out
def run(seed,b,mode):
    path,label,env=b; pol,files,ents=gen(seed); w=R/f'{seed}-{label}-{mode}'
    shutil.rmtree(w,ignore_errors=True); (w/'src').mkdir(parents=True)
    for f,t in files.items(): (w/'src'/f).write_text(t)
    (w/'policy').write_text(pol); s=w/'src'
    (w/'cdb.json').write_text(json.dumps([{'directory':str(s),'file':str(f),'arguments':['clang++-19','-std=c++20','-I'+str(s),'-c',str(f)]} for f in sorted(s.glob('*.cpp'))]))
    srcs=[str(p) for p in sorted(s.glob('*.cpp'))]
    p=sh(['clang++-19','-std=c++20','-w','-Isrc',*srcs,'-o','pre'],w)
    if p.returncode: return dict(stop='PREBAD '+p.stderr[:300])
    fl=[] if mode=='ord' else os.environ.get('LADFLAGS','--site-ladders --judge-rounds 40').split()
    r=sh([path,'migrate','run','--from','llvm','--to','mason','-j','1',*fl,'--db','cdb.json','--owned','src','--store','store','--summary','s.json','--relative-to','src','--patch','p','--vfs','v.json','--policy','policy'],w,{'SLIP_HARNESS':'1',**env})
    (w/'out').write_text(r.stdout+r.stderr)
    if not (w/'s.json').exists(): return dict(stop='ERR '+(r.stdout+r.stderr)[-300:])
    d=json.loads((w/'s.json').read_text()); c=d['stayer_census']
    post='-'; sp={}
    img={f:t for f,t in files.items()}
    if (w/'p').exists() and (w/'p').read_text():
        q=sh(['clang++-19','-std=c++20','-w','-Isrc','-ivfsoverlay','v.json',*srcs,'-o','post'],w)
        post='ok' if q.returncode==0 and sh(['./post'],w).returncode==sh(['./pre'],w).returncode else 'BAD '+(re.findall(r'error: .*|undefined.*',q.stderr) or ['val'])[0][:90]
        shutil.copytree(w/'src',w/'img'); sh(['patch','-p0','-d','img','-i','../p'],w)
        for f in files: img[f]=(w/'img'/f).read_text()
    for f,t in img.items():
        for e,x in sides(t).items(): sp.setdefault(e,set()).update(x)
    stays={l.split()[1][6:] for l in pol.split('\n') if l}
    j=(d['rounds'][-1].get('site_ladders') or {}).get('blame') or []
    return dict(stop=d['stop_reason'],mv=c['movers'],post=post,moved={e for e,x in sp.items() if x=={'mason'}},split={e for e,x in sp.items() if len(x)>1},viol={e for e in stays if 'mason' in sp.get(e,())},j=len(j))
if __name__=='__main__':
    s0,n=int(sys.argv[1]),int(sys.argv[2]); bins=[]
    for a in sys.argv[3:]:
        p,l,*e=a.split(':'); bins.append((p,l,dict(x.split('=') for x in e if x)))
    jobs=[(s,b,m) for s in range(s0,s0+n) for b,m in [(bins[0],'ord')]+[(b,'lad') for b in bins]]
    with cf.ThreadPoolExecutor(10) as ex: res=list(ex.map(lambda a:run(*a),jobs))
    by={}
    for (s,b,m),r in zip(jobs,res): by.setdefault(s,{})[b[1] if m=='lad' else 'ord']=r
    tot={}
    for s,v in by.items():
        for k,r in v.items():
            t=tot.setdefault(k,{}); 
            for key in (r['stop'][:40],'post:'+r.get('post','')[:3],'split:%d'%bool(r.get('split')),'viol:%d'%bool(r.get('viol'))): t[key]=t.get(key,0)+1
            t['movers']=t.get('movers',0)+(r.get('mv') or 0); t['judges']=t.get('judges',0)+r.get('j',0)
        base=v[bins[0][1]]
        for b in (bins if os.environ.get('LADFLAGS') else bins[1:]):
            x=v[b[1]]; o=v['ord']
            if 'moved' not in x or 'moved' not in base or 'moved' not in o: continue
            lost=base['moved']-x['moved']; less=o['moved']-x['moved']
            if lost or less or x['split'] or x['viol'] or x['post'][:3]=='BAD' or x['stop']!='refusal_free':
                print(s,b[1],'stop',x['stop'],x['post'],'| lost vs base',sorted(lost),'(base split',sorted(base['split']),base['post'],') | less than ord',sorted(less),'| split',sorted(x['split']),'viol',sorted(x['viol']))
    for k,t in tot.items(): print(k,dict(sorted(t.items())))
