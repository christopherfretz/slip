import json,os,shutil,subprocess,sys,re
from concurrent.futures import ThreadPoolExecutor
X='$BUILD/779-scratch/slip-x'
EXE={'main':'$BUILD/results/slip-main-778508034c'}
for r in os.environ.get('RULES','head').split(','): EXE[r]=X if r!='head' else '$BUILD/779-scratch/slip-fin'
EXE.update(dict(a.split('=') for a in os.environ.get('EXTRA','').split() ))
ONLY='''#pragma once
namespace legacy { constexpr int only() { return 1; } struct Only { int v = 1; int get() const { return v; } }; }
#define K() only()
#define TYPE() Only
'''
ALONE='''namespace legacy { int k() { return 3; } }
namespace other { namespace acme { int k(); } }
using namespace other;
int n() { return legacy::k(); }
'''
def chain(c,decl=''):
    uses=''.join(f'#define C{i}() f{i}()\n' for i in range(c-1)); each=''.join(f'int f{i+1}() {{ return C{i}(); }}\n' for i in range(c-1))
    return ONLY+uses, f'#include "dep/dep.h"\n{decl}namespace legacy {{\nint f0() {{ return K(); }}\n{each}}}\nint n();\nint main() {{ return legacy::f{c-1}() + n(); }}\n'
def base(c=10):
    d,m=chain(c); return {'dep/dep.h':d,'m.cpp':m,'n.cpp':ALONE}
def fresh(c,calls,k=True):
    d,m=chain(c,'#include "f.h"\n'); h='#pragma once\nnamespace legacy {\n'+''.join(f'int f{i}();\n' for i in range(c))+'}\n'
    u=''.join(f'int u{i}() {{ return f{i}(); }}\n' for i in calls)
    n='#include "f.h"\n'+(ALONE if k else 'namespace legacy { int k() { return 3; } }\nnamespace other { }\nusing namespace other;\nint n() { return ::legacy::k(); }\n')+'namespace other { namespace legacy { int z(); } }\nnamespace legacy {\n'+u+'}\n'
    return {'dep/dep.h':d,'m.cpp':m,'n.cpp':n,'f.h':h}
def pairs(c,calls):
    # each f_i in `calls` also has an overload that moves; n.cpp names the set in a using-declaration
    d,m=chain(c,'#include "f.h"\n')
    h='#pragma once\nnamespace legacy {\n'+''.join(f'int f{i}();\n'+(f'inline int f{i}(int v) {{ return v; }}\n' if i in calls else '') for i in range(c))+'}\n'
    n='#include "f.h"\n'+ALONE+'namespace use {\n'+''.join(f'using legacy::f{i};\n' for i in calls)+'}\n'
    return {'dep/dep.h':d,'m.cpp':m,'n.cpp':n,'f.h':h}
def own(c,each,last=True):
    d,_=chain(c); T='namespace other { namespace acme { int z(); } }\nusing namespace other;\n'
    body=''.join(f'int f{i}() {{ return {"K" if i==0 else "C%d"%(i-1)}(){" + zero()" if each else ""}; }}\n' for i in range(c))
    m='#include "dep/dep.h"\n#include "k.h"\n'+T+'namespace legacy {\n'+body+f'}}\nint n();\nint main() {{ return legacy::f{c-1}() + n(); }}\n'
    n='#include "k.h"\n'+T+'namespace legacy {\nint solo() { return 0; }\nint zero() { return '+('solo()' if last else '0')+'; }\nint k() { return 3; }\n}\nint n() { return legacy::k(); }\n'
    return {'dep/dep.h':d,'m.cpp':m,'n.cpp':n,'k.h':'#pragma once\nnamespace legacy { int zero(); }\n'}
def nest(c,each,last=True):
    # `acme::` is right in a function that moves, and names `legacy::acme` in one that stays
    d,_=chain(c); d+='namespace legacy { namespace acme { int z(); } }\n'
    body=''.join(f'int f{i}() {{ return {"K" if i==0 else "C%d"%(i-1)}(){" + legacy::zero()" if each else ""}; }}\n' for i in range(c))
    m='#include "dep/dep.h"\n#include "k.h"\nnamespace legacy {\n'+body+f'}}\nint n();\nint main() {{ return legacy::f{c-1}() + n(); }}\n'
    n='#include "dep/dep.h"\n#include "k.h"\nnamespace legacy {\nint solo() { return 0; }\nint zero() { return '+('legacy::solo()' if last else '0')+'; }\nint k() { return 3; }\n}\nint n() { return legacy::k(); }\n'
    return {'dep/dep.h':d,'m.cpp':m,'n.cpp':n,'k.h':'#pragma once\nnamespace legacy { int zero(); }\n'}
P={'nest':nest(10,True),'nlast':nest(10,False),'neach':nest(10,True,False),'own':own(10,True),'olast':own(10,False),'oeach':own(10,True,False),'pairs':pairs(10,range(10)),'plate':pairs(10,[9]),'test':base(),'each':fresh(10,range(10)),'each-nok':fresh(10,range(10),False),'late':fresh(10,[8]),'late-nok':fresh(10,[8],False)}
P['mix']=nest(10,False); P['mix']['n.cpp']='namespace other { namespace acme { int z(); } }\n'+P['mix']['n.cpp'].replace('int n() { ','int n() { using namespace other; ')
def early(c):
    # only the first stay needs the second spelling: `n.cpp` names `f0`, which stays
    p=base(c); m=p['m.cpp']; p['n.cpp']='namespace legacy { int f0(); int k() { return 2; } }\nnamespace other { namespace acme { int k(); } }\nint n() { return legacy::k() + ({ using namespace other; legacy::f0(); }); }\n'
    return p
P['early']=early(10)
for c in (20,30,34,36,37,38,39,40,45): P[f'early{c}']=early(c); P[f'test{c}']=base(c); P[f'nest{c}']=nest(c,True)
def mix(c):
    q=nest(c,False); q['n.cpp']='namespace other { namespace acme { int z(); } }\n'+q['n.cpp'].replace('int n() { ','int n() { using namespace other; '); return q
for c in (20,30,34,36,37,38,39,40,45): P[f'mix{c}']=mix(c)
for n in list(P):
    if any(ch.isdigit() for ch in n):
        q=dict(P[n]); q['m.cpp']=q['m.cpp'].replace('int n();\nint main() {','int own() { return 0; } }\nint n();\nint main() {').replace('}\nint own','int own').replace('+ n();','+ n() + legacy::own();'); P[n]=q
def val(r,std):
    o=[]
    for f in ('m.cpp','n.cpp'):
        q=subprocess.run(['clang++-19','-std='+std,'-I'+r,'-w','-c',f'{r}/{f}','-o',f'{r}/../{f}.o'],capture_output=True,text=True)
        if q.returncode: return q.stderr[:200]
        o.append(f'{r}/../{f}.o')
    q=subprocess.run(['clang++-19',*o,'-o',r+'/../x'],capture_output=True,text=True)
    return subprocess.run([r+'/../x']).returncode if q.returncode==0 else q.stderr[:200]
def run(a):
    n,std,b,t=a; d=f'$BUILD/779-scratch/w/{n}-{std}-{b}-{t}'; shutil.rmtree(d,ignore_errors=True); r=d+'/s'
    for f,x in P[n].items(): os.makedirs(os.path.dirname(f'{r}/{f}'),exist_ok=True); open(f'{r}/{f}','w').write(x)
    v=val(r,std)
    json.dump([{'directory':r,'file':f'{r}/{f}','arguments':['/usr/bin/clang++-19','-std='+std,'-I'+r,'-c',f'{r}/{f}']} for f in ('m.cpp','n.cpp')],open(d+'/cdb.json','w'))
    o=subprocess.run([EXE[t],'migrate','run','--db',d+'/cdb.json','--from','legacy','--to','acme','--owned',r,'--readonly',r+'/dep','--store',d+'/st','-j','1','--patch',d+'/p','--summary',d+'/q','--relative-to',r,'--judged-control','--judge-rounds',str(b)],env={**os.environ,'SLIP_HARNESS':'1','XRULE':t},capture_output=True,text=True)
    open(d+'/err','w').write(o.stdout+o.stderr)
    try: q=json.load(open(d+'/q'))
    except Exception: return a,'FAILED '+o.stderr[:300]
    c=q['rounds'][0]['site_ladders']['judged_control']; s=c['stays']; p=open(d+'/p').read(); w=v
    if p: shutil.copytree(r,d+'/i'); subprocess.run(['patch','-p0','-s'],cwd=d+'/i',input=p,text=True); w=val(d+'/i',std)
    names=[('all of m.cpp' if len(x['units'])>1 or x['files'] else x['units'][0]['name'].split('::')[-1])+':'+x['units'][0]['reason'] for x in s]
    return a,(q['stop_reason'],q['judge_rounds'],[x['judgments'] for x in s],c['judgments'],[x['original_text_judgments'] for x in s] if s and 'original_text_judgments' in s[0] else '-',names,len(q['sides']['movers']) if 'sides' in q else '?',hash(p.replace(d,''))%9973 if p else 'empty',f'value {v}->{w}')
if __name__=='__main__':
    ps=sys.argv[1].split(','); ss=sys.argv[2].split(','); bs=[int(x) for x in sys.argv[3].split(',')]
    os.environ['PYTHONHASHSEED']='0'
    with ThreadPoolExecutor(8) as ex:
        for a,r in ex.map(run,[(n,s,b,t) for n in ps for s in ss for b in bs for t in EXE]): print(*a,*(r if isinstance(r,tuple) else (r,)),flush=True)
