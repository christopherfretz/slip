# chain.py <slip> <tag> [name...]: chains of concepts, engine mode, llvm::sys -> llvm::msys; judgments, searches, what stays
import subprocess,os,json,shutil,sys,re
from concurrent.futures import ThreadPoolExecutor
EXE,TAG=sys.argv[1:3]; ONLY=sys.argv[3:]; W='$BUILD/tokdef/chain/'+TAG
src=open('$BUILD/wt/tokdefc/crates/slip_cli/tests/migrate_run/derived_rows/entity.txt').read()
def fam(n):
    b=src.split(f'//== {n} ')[1].split('//== ')[0]; stay=re.findall(r'^//stay (\S+)',b,re.M)
    h,m=b.split('//-- fwd.h\n')[1].split('//-- m.cpp\n'); return {n+'_fwd.h':h,n+'_m.cpp':m},stay
def chain(p,n,style):
    """h uses C1, Ci uses Ci+1, the last asks for probe. style: hdr = each concept in a header with a declaration that stays; one = all in one header"""
    q=f'{p}'; f={}; stay=[]; o=lambda b:f'namespace llvm::sys {{ namespace {q} {{\n{b}\n}} }}\n'
    f[f'{q}_e.h']=f'#pragma once\nnamespace llvm::msys {{ namespace {q} {{ struct E {{ }}; }} }}\n'
    inc=[f'{q}_e.h']; keep=''
    for i in range(n,0,-1):
        body=f'C{i+1}<T>' if i<n else 'requires (const T& t) { probe(t, 0); }'
        name=f'{q}_c{i}.h' if style!='one' else f'{q}_c.h'
        t=f'#define BOTH{i}_{q} template<class T> concept C{i} = {body}; void keep{i}();\n'+o(f'BOTH{i}_{q}')
        if name in f: f[name]+=t
        else: f[name]='#pragma once\n'+''.join(f'#include "{x}"\n' for x in inc[-1:])+t; inc.append(name)
        stay.append(f'llvm::sys::{q}::keep{i}'); keep+=f'void llvm::sys::{q}::keep{i}() {{ }}\n'
    f[f'{q}_m.cpp']=f'#include "{inc[-1]}"\n'+o(f'int probe(const msys::{q}::E&, int); template<class T> int h() {{ if constexpr (C1<T>) return 50; else return 7; }} int g() {{ return h<msys::{q}::E>(); }}')+keep+f'int main() {{ return llvm::sys::{q}::g(); }}\n'
    return f,stay
def vchain(p,n):
    """C as in the family; vn uses vn-1 uses ... uses C, all in the source"""
    q=p; f={f'{q}_f.h':f'#pragma once\nnamespace llvm::msys {{ namespace {q} {{ struct E {{ }}; }} }}\nnamespace llvm::sys {{ namespace {q} {{\n#define BOTH_{q} template<class T> concept C = requires (const T& t) {{ probe(t, 0); }}; void keep();\nBOTH_{q}\n}} }}\n'}
    v='template<class T> constexpr int v1 = C<T> ? 50 : 7;'+''.join(f' template<class T> constexpr int v{i} = v{i-1}<T>;' for i in range(2,n+1))
    f[f'{q}_m.cpp']=f'#include "{q}_f.h"\nnamespace llvm::sys {{ namespace {q} {{ int probe(const msys::{q}::E&, int); {v} int g() {{ return v{n}<msys::{q}::E>; }} }} }}\nvoid llvm::sys::{q}::keep() {{ }}\nint main() {{ return llvm::sys::{q}::g(); }}\n'
    return f,[f'llvm::sys::{q}::keep']
def wchain(p,n):
    """every link has its concept that stays, and the link before it: refused at n places at once"""
    q=p; f={f'{q}_f.h':f'#pragma once\nnamespace llvm::msys {{ namespace {q} {{ struct E {{ }}; }} }}\nnamespace llvm::sys {{ namespace {q} {{\n'+''.join(f'#define BOTH{i}_{q} template<class T> concept C{i} = requires (const T& t) {{ probe(t, {i}); }}; void keep{i}();\nBOTH{i}_{q}\n' for i in range(1,n+1))+'} }\n'}
    v='template<class T> constexpr int v0 = 0;'+''.join(f' template<class T> constexpr int v{i} = v{i-1}<T> + (C{i}<T> ? 50 : 7);' for i in range(1,n+1))
    f[f'{q}_m.cpp']=f'#include "{q}_f.h"\nnamespace llvm::sys {{ namespace {q} {{ int probe(const msys::{q}::E&, int); {v} int g() {{ return v{n}<msys::{q}::E>; }} }} }}\n'+''.join(f'void llvm::sys::{q}::keep{i}() {{ }}\n' for i in range(1,n+1))+f'int main() {{ return llvm::sys::{q}::g(); }}\n'
    return f,[f'llvm::sys::{q}::keep{i}' for i in range(1,n+1)]
def seq(p,n,defer):
    """link i breaks only when the type X(i-1) of the link before it stays: v_i asks C_i of X(i-1), whose probe is in this file"""
    q=p; f={f'{q}_0.h':f'#pragma once\nnamespace llvm::msys {{ namespace {q} {{ struct X0 {{ }}; }} }}\n'}; stay=[]
    for i in range(1,n+1):
        X=f'msys::{q}::X0' if i==1 else f'X{i-1}'; prev=f'{q}_{i-1}.h'
        k=lambda t,x:f'#define BOTH{t}{i}_{q} template<class T> concept {t}{i} = requires (const T& t) {{ {x}{i}(t, 0); }}; void keep{t}{i}();\nnamespace llvm::sys {{ namespace {q} {{\nBOTH{t}{i}_{q}\n}} }}\n'
        f[f'{q}_c{i}.h']='#pragma once\n'+k('C','probe'); f[f'{q}_{i}.h']=f'#pragma once\nnamespace llvm::sys {{ namespace {q} {{ struct X{i} {{ }}; }} }}\n'
        f[f'{q}_u{i}.cpp']=f'#include "{prev}"\n#include "{q}_c{i}.h"\nnamespace llvm::sys {{ namespace {q} {{ struct X{i}; int probe{i}(const {X}&, int); template<class T> constexpr int v{i} = C{i}<T> ? 50 : 7; int g{i}() {{ return v{i}<{X}>; }} }} }}\nvoid llvm::sys::{q}::keepC{i}() {{ }}\nint main() {{ return llvm::sys::{q}::g{i}(); }}\n'; stay.append(f'llvm::sys::{q}::keepC{i}')
        if defer:
            f[f'{q}_b{i}.h']='#pragma once\n'+k('D','look')
            f[f'{q}_d{i}.cpp']=f'#include "{prev}"\n#include "{q}_b{i}.h"\nnamespace llvm::sys {{ namespace {q} {{ int look{i}(const {X}&, int); template<class T> int f{i}(T) {{ return 7; }} template<D{i} T> int f{i}(T) {{ return 50; }} int e{i}() {{ return f{i}({X}{{}}); }} }} }}\nvoid llvm::sys::{q}::keepD{i}() {{ }}\nint main() {{ return llvm::sys::{q}::e{i}(); }}\n'; stay.append(f'llvm::sys::{q}::keepD{i}')
    return f,stay
FREE=({'free.h':'#pragma once\nnamespace llvm::sys { int moves(int x); }\n','free_m.cpp':'#include "free.h"\nint llvm::sys::moves(int x) { return x; }\nint main() { return llvm::sys::moves(3); }\n'},[])
ONE=[FREE,fam('satisfied_param_other_23')]
P={}
for n in (1,2,4,6):
    for s in ('hdr','one'): P[f'{s}{n}']=[FREE,chain(f'{s}{n}',n,s)]; P[f'{s}{n}-beside']=ONE+[chain(f'{s}{n}',n,s)]
    P[f'v{n}']=[FREE,vchain(f'v{n}x',n)]; P[f'v{n}-beside']=ONE+[vchain(f'v{n}x',n)]
    P[f'w{n}']=[FREE,wchain(f'w{n}x',n)]; P[f'w{n}-beside']=ONE+[wchain(f'w{n}x',n)]
for n in (1,2,3,4,6,18,19,20): P[f's{n}']=[FREE,seq(f's{n}x',n,0)]; P[f's{n}-beside']=ONE+[seq(f's{n}x',n,0)]; P[f'd{n}']=[FREE,seq(f'd{n}x',n,1)]; P[f'd{n}-beside']=ONE+[seq(f'd{n}x',n,1)]
LIMS=[int(x) for x in os.environ.get('LIMS','0').split(',')]
def run(a):
    name,lim=a; d=f'{W}/{name}-{lim}'; shutil.rmtree(d,ignore_errors=True); r=d+'/s'; os.makedirs(r); st=[]
    for f,s in P[name]:
        st+=s
        for x,t in f.items(): open(f'{r}/{x}','w').write(t)
    v={}
    for m in sorted(os.listdir(r)):
        if m.endswith('.cpp'): v[m]=val(r,m)
    json.dump([{'directory':r,'file':m,'arguments':['clang++-19','-std=c++23','-I.','-c',m,'-o',m+'.o']} for m in v],open(d+'/cdb.json','w'))
    if st: open(d+'/policy','w').write(POL(st))
    o=subprocess.run([EXE,'migrate','run','--from','llvm::sys','--to','llvm::msys','-j','1','--judged-control',*(['--judge-rounds',str(lim)] if lim else []),'--db',d+'/cdb.json',*(['--policy',d+'/policy'] if st else []),'--owned',r,'--store',d+'/st','--patch',d+'/p','--summary',d+'/q','--relative-to',r],env={**os.environ,'SLIP_HARNESS':'1'},capture_output=True,text=True)
    open(d+'/err','w').write(o.stdout+o.stderr)
    try: q=json.load(open(d+'/q'))
    except Exception: return f'{name} {lim} FAILED {o.stderr[:300]}'
    c=((q.get('rounds') or [{}])[-1].get('site_ladders') or {}).get('judged_control') or {}
    ss=[[s['judgments']]+sorted({u['name'].split('::',2)[2]+'!'+u['reason'][:4] for u in s['units']}) for s in c.get('stays',[])]
    p=open(d+'/p').read() if os.path.exists(d+'/p') else ''; w=''
    if p:
        shutil.copytree(r,d+'/i'); subprocess.run(['patch','-p0','-s'],cwd=d+'/i',input=p,text=True); v2={m:val(d+'/i',m) for m in v}; w=' WRONG' if v2!=v else ' values equal'
    return f"{name}{'@'+str(lim) if lim else ''} {lim} {q['stop_reason']} judged {q['judge_rounds']} published {bool(p)}{w} moved {sorted(x for x in q.get('changed_files') or [])} stays {ss}"+(f' SRC {v}' if any(isinstance(x,str) for x in v.values()) else '')
def val(r,m):
    x=r+'/../'+m+'.'+os.path.basename(r)+'.x'; q=subprocess.run(['clang++-19','-std=c++23','-w','-I.',m,'-o',x],cwd=r,capture_output=True,text=True)
    return subprocess.run([x]).returncode if q.returncode==0 else 'ERR '+q.stderr[:300]
POL=lambda st:''.join(f'stay {s}\n' for s in st)
if __name__=='__main__':
    with ThreadPoolExecutor(4) as ex:
        for l in ex.map(run,[(n,l) for n in P if not ONLY or n in ONLY for l in LIMS]): print(l,flush=True)
