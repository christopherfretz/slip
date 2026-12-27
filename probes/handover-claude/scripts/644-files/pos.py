"""pos.py <label> <slip> <J> <modes> [name part]: an array of variable length per position; the bound or the element type names what another entity takes over after the move. One JSON line a run."""
import json,os,pathlib,shutil,subprocess,sys,collections
from concurrent.futures import ThreadPoolExecutor
CC='/usr/bin/clang++-19'; GX='/usr/bin/g++-14'
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','SLIP_JOBSERVER_FIFO','JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
def sh(*a,**k): return subprocess.run([str(x) for x in a],capture_output=True,text=True,env=env,errors='replace',timeout=600,**k)
N='int(sizeof({x}) / sizeof({e}))'
# position: (body, functions before h). @B bound, @E element, @N the value from object x: count for a bound, bytes for an element
P={
'var':('@E a[@B]; return @N(a);',''),
'size_of':('return @N(@E[@B]);',''),
'pointer':('@E (*p)[@B] = nullptr; return @N(*p);',''),
'typedef':('typedef @E A[@B]; return @N(A);',''),
'alias':('using A = @E[@B]; A x; return @N(x);',''),
'outer':('@E a[@B][3]; return @N(a) / 3;',''),
'inner':('@E a[2][@B]; return @N(a[0]);',''),
'param_pointer':('return k(t, nullptr);','@Tinline int k(@S t, @E (*p)[@B]) { return @N(*p); }\n'),
'cast':('char b[999] = {}; auto p = (@E (*)[@B])b; return @N(*p);',''),
'lambda':('@E a[@B]; auto l = [&] { return @N(a); }; return l();',''),
'typeof':('@E a[@B]; __typeof__(a) b; return @N(b);',''),
'range':('@E a[@B]; int n = 0; for (@E &x : a) { (void)x; n += @V; } return n;',''),
'unused':('using A = int[(last = @R, 1)]; return last;',''),
'param_array':('return k(t, nullptr);','@Tinline int k(@S t, @E a[(last = @R, 1)]) { return last; }\n'),
}
FAR='template <class T, class = void> int w(T, int) { return 50; }'
# kind: (template, bound, element, prelude at global scope, in legacy, in acme when wrong, in acme when right)
K={
'dependent':(1,'w(t, 0)','int','','template <class T> int w(T, long) { return 7; }',FAR,'template <class T> int w(T, long, long) { return 50; }'),
'adl':(0,'w(t, 0)','int','','template <class T> int w(T, long) { return 7; }',FAR,'template <class T> int w(T, long, long) { return 50; }'),
'ordinary':(0,'g(1)','int','inline int g(int) { return 7; }\n','','inline int g(int) { return 50; }','inline int q(int) { return 50; }'),
'macro':(0,'BOUND','int','#define BOUND w(t, 0)\n','template <class T> int w(T, long) { return 7; }',FAR,'template <class T> int w(T, long, long) { return 50; }'),
'element':(0,'n','E','struct E { char c[7]; };\n','','struct E { char c[50]; };','struct Q { char c[50]; };'),
'element_t':(1,'n','E','struct E { char c[7]; };\n','','struct E { char c[50]; };','struct Q { char c[50]; };'),
}
def prog(pos,kind,wrong):
    tm,b,e,glob,own,bad,ok=K[kind]; el=kind.startswith('element'); body,pre=P[pos]
    if el and pos in('unused',): return None
    def f(s):
        if el and pos=='param_array': s=s.replace('last = @R, 1','last = int(sizeof(@E)), n').replace('return k(t, nullptr);','return k(t, nullptr);')
        s=s.replace('@Tinline','template <class T> inline' if tm else 'inline').replace('@S','T' if tm else 'S')
        import re
        s=re.sub(r'@N\(((?:[^()]|\([^()]*\))*)\)',(lambda m:f'int(sizeof({m[1]}))') if el else (lambda m:f'int(sizeof({m[1]}) / sizeof(int))'),s)
        s=s.replace('@V','int(sizeof(x))' if el else '1')
        return s.replace('@B',b).replace('@R',b).replace('@E',e)
    body,pre=f(body),f(pre)
    if tm: body=body.replace('k(t, nullptr)','k<T>(t, nullptr)')
    if el: body='int n = 1; (void)n; '+body
    if el and pre: pre=pre.replace('(@S t'.replace('@S','T' if tm else 'S'),'('+('T' if tm else 'S')+' t'); pre='inline int n = 1;\n'+pre
    h=('template <class T> ' if tm else '')+f'inline int h({"T" if tm else "S"} t) {{ (void)t; {body} }}\n'
    dep='#pragma once\nnamespace acme { struct U {}; '+(bad if wrong else ok)+' }\n'
    return {'dep/d.h':dep,'src/m.cpp':glob+'#include "dep/d.h"\nnamespace legacy { struct S {}; inline int last = 0; '+own+'\n'+pre+h+'}\nint main() { return legacy::h(legacy::S()); }\n'}
J=[(f'{p}|{k}|{"wrong" if w else "right"}',s,prog(p,k,w)) for p in P for k in K for w in(1,0) if prog(p,k,w) for s in('c++17','c++20','c++23')]
def one(j,W,slip):
    (n,std,fs),mode=j; d=W/(n.replace('|','_')+std+mode); shutil.rmtree(d,ignore_errors=True)
    for f,t in fs.items(): (d/f).parent.mkdir(parents=True,exist_ok=True); (d/f).write_text(t)
    s=d/'src'; r=dict(name=n,std=std,mode=mode)
    def val(cc,root,o):
        q=sh(cc,'-std='+std,'-w','-I'+str(root),root/'src/m.cpp','-o',d/o)
        return sh(d/o).returncode if not q.returncode else 'NOCOMPILE '+next((l for l in q.stderr.splitlines() if 'error' in l or 'undefined' in l),'')[-140:]
    r['pre']=val(CC,d,'a'); r['pre_gcc']=val(GX,d,'ag')
    if r['pre']!=7: r['st']='bad'; return r
    (d/'cdb.json').write_text(json.dumps([dict(directory=str(s),file='m.cpp',arguments=[CC,'-std='+std,'-w','-I'+str(d),'-c','m.cpp'])]))
    q=sh(slip,'migrate','run','--from','legacy','--to','acme','-j','1',*(['--site-ladders','--judge-rounds','20'] if mode=='lad' else []),'--db',d/'cdb.json','--owned',s,'--store',d/'st','--patch',d/'p','--summary',d/'s.json','--relative-to',s,cwd=d)
    S=json.loads((d/'s.json').read_text()) if (d/'s.json').exists() else {}
    r['stop']=S.get('stop_reason'); r['exit']=q.returncode
    txt=json.dumps(S); r['vla']='VariableArray' in txt+q.stdout+q.stderr
    if not S: r['st']='run '+q.stderr[-300:]
    elif not (d/'p').exists() or not (d/'p').read_text().strip(): r['st']='nothing'
    else:
        post=d/'post'; shutil.copytree(s,post/'src'); shutil.copytree(d/'dep',post/'dep')
        a=sh('patch','-p1','-s','-i',d/'p',cwd=post/'src')
        if a.returncode: a=sh('patch','-p0','-s','-i',d/'p',cwd=post/'src')
        r['patch']=a.returncode; t=(post/'src/m.cpp').read_text(); r['pinned']=any(x in t for x in('namespace legacy {','using legacy::')) ; r['after']=t
        r['post']=val(CC,post,'b'); r['post_gcc']=val(GX,post,'bg'); n=lambda v:'NOCOMPILE' if str(v).startswith('NOCOMPILE') else v; r['st']='same' if r['post']==7 and n(r['post_gcc'])==n(r['pre_gcc']) else 'WRONG'
    shutil.rmtree(d/'st',ignore_errors=True); return r
if __name__=='__main__':
    label,slip,n,modes=sys.argv[1:5]; part=sys.argv[5] if len(sys.argv)>5 else ''
    W=pathlib.Path('$BUILD/644-scratch/pos')/label; k=collections.defaultdict(list)
    with ThreadPoolExecutor(int(n)) as ex, open(f'$BUILD/644-scratch/pos-{label}.jsonl','w') as o:
        for r in ex.map(lambda j: one(j,W,slip),[(j,m) for j in J if part in j[0] and j[1] in os.environ.get('STD','c++17 c++20 c++23').split() for m in modes.split(',')]): o.write(json.dumps(r)+'\n'); o.flush(); k[r['name'],r['mode']].append((r['std'][3:],r['st']+('+legacy' if r.get('pinned') else ''),r['pre'],r['pre_gcc'],r.get('post'),r.get('post_gcc'),r['vla'] if 'vla' in r else ''))
    for x,v in k.items(): print(*x,v if len({y[1:] for y in v})>1 else ('all',)+v[0][1:])
