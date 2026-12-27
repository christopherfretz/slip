"""failed / successful deductions with T = char[N] of a stringized literal; run, build, verify rows"""
import json,os,pathlib,re,shutil,subprocess,sys
from concurrent.futures import ThreadPoolExecutor
H=pathlib.Path('$BUILD/609-scratch/q1'); CC='/usr/bin/clang++-19'
B={'main':'$BUILD/609-scratch/slip-m3d','merge':'$BUILD/609-scratch/slip-j'}
if os.environ.get('T611'): B={'merge':B['merge'],'t611':'$BUILD/609-scratch/slip-611x','trial':'$BUILD/611-scratch/slip-dbg'}; H=H/'t611'
if os.environ.get('DBG'): B={'dbg':'$BUILD/611-scratch/slip-dbg'}; H=H/'dbg'
OS='''#pragma once
namespace llvm {
template <bool B, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <class T> struct is_lref { static constexpr bool value = false; };
template <class T> struct is_lref<T &> { static constexpr bool value = true; };
struct base { int n = 0; base &operator<<(const char *) { n = 7; return *this; } };
struct os : base {};
template <class S, class T> typename enable_if<!is_lref<S>::value, S &&>::type operator<<(S &&s, const T &) { return static_cast<S &&>(s); }
%s
namespace sys { inline int open(int x) { return x; } }
}
'''
def m(body,mac='#define CHECK(x) if (x) { llvm::os o; o << #x ": failed"; r = o.n; }\n',pre=''): return '#include "os.h"\n'+mac+pre+'int t() { int r = 0; '+body+' return r; }\nint main() { return t(); }\n'
TICK='template <class T> int tick(const T &) { static int n = 0; return ++n; }'
TM='#define CHECK(x) r = 10 * tick(#x) + (x) - 1;\n'
SEL='template <unsigned long N, class = typename enable_if<N == 19>::type> os &operator<<(os &o, const char (&)[N]) { o.n = 50; return o; }'
LAM=lambda b:'auto l = [&] { '+b+' }; l();'
P={
# failed deduction, T = char[20] -> char[21]
'fail_plain':(OS%'',m('CHECK(llvm::sys::open(1))')),
'fail_lambda':(OS%'',m(LAM('CHECK(llvm::sys::open(1))'))),
'fail_member':(OS%'',m('struct G { int f() { int r = 0; CHECK(llvm::sys::open(1)) return r; } }; r = G().f();')),
'fail_typedvar':(OS%'',m('{ llvm::os o; llvm::base &q = o << S(llvm::sys::open(1)); r = q.n; }',mac='#define S(x) #x + (x) - 1\n')),
'fail_localvar':(OS%'',m('{ llvm::os o; auto &q = o << S(llvm::sys::open(1)); r = q.n; }',mac='#define S(x) #x + (x) - 1\n')),
# the deduction succeeds and the static of the specialisation counts: "llvm::msys::open(1)" is 20 with its zero
'ok_plain':(OS%TICK,m('CHECK(llvm::sys::open(1)) r += tick("0123456789012345678");',TM,'using llvm::tick;\n')),
'ok_lambda':(OS%TICK,m(LAM('CHECK(llvm::sys::open(1))')+' r += tick("0123456789012345678");',TM,'using llvm::tick;\n')),
# an overload chosen by the length
'sel_plain':(OS%SEL.replace('19',str(len('llvm::sys::open(1): failed')+1)),m('CHECK(llvm::sys::open(1))')),
'sel_lambda':(OS%SEL.replace('19',str(len('llvm::sys::open(1): failed')+1)),m(LAM('CHECK(llvm::sys::open(1))'))),
}
BM="""#pragma once
template <bool B, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
namespace llvm::sys {
template <class E> struct is_mask { static constexpr bool value = %s; };
template <class E, class = typename enable_if<is_mask<E>::value>::type> constexpr E operator|(E, E) { return static_cast<E>(50); }
}
"""
VI='#pragma once\n#include "../bm.h"\nnamespace llvm::sys { enum Flags { RO = 2, WO = 5 }; %sinline unsigned f() { %s } }\n'
VM='#include "os.h"\nint main() { return llvm::sys::f(); }\n'
def v(body,pre='',mask='false'): return (VI%(pre,body),VM,BM%mask)
for tag,mask in(('fail','false'),('sel','true')):
    P[tag+'_ret']=v('return RO | WO;',mask=mask)
    P[tag+'_varinit']=v('unsigned B = RO | WO; return B;',mask=mask)
    P[tag+'_vmember']=v('struct G { unsigned g() { return RO | WO; } }; return G().g();',mask=mask)
    P[tag+'_nsdmi']=v('struct G { unsigned b = RO | WO; }; return G().b;',mask=mask)
    P[tag+'_ctorinit']=v('struct G { unsigned b; G() : b(RO | WO) {} }; return G().b;',mask=mask)
    P[tag+'_mvar']=v('struct G { unsigned g() { unsigned B = RO | WO; return B; } }; return G().g();',mask=mask)
    P[tag+'_mlambda']=v('struct G { unsigned g() { return [] { return RO | WO; }(); } }; return G().g();',mask=mask)
    P[tag+'_llambda']=v('return [] { return [] { return RO | WO; }(); }();',mask=mask)
    P[tag+'_nested']=v('struct G { struct K { unsigned g() { return RO | WO; } }; }; return G::K().g();',mask=mask)
P['sel_member']=(P['sel_lambda'][0],P['fail_member'][1])
def sh(x,**k):
    e=dict(os.environ,SLIP_HARNESS='1'); [e.pop(v,None) for v in('MAKEFLAGS','CARGO_MAKEFLAGS','SLIP_JOBSERVER_FIFO','JOBSERVER_FIFO')]
    return subprocess.run(['nice','-n','10']+[str(i) for i in x],capture_output=True,text=True,env=e,**k)
def vals(d,std,tag):
    o=[]
    for cc in(CC,'g++-14'):
        x=d.parent/(tag+cc[-2:]); c=sh([cc,'-w','-std='+std,d/'m.cpp','-o',x]); o.append(sh([x]).returncode if c.returncode==0 else 'NB '+c.stderr[:200])
    return o
def run(slip,r,src,std,b):
    d=r/b; d.mkdir()
    q=sh([slip,'migrate','run','--from','llvm::sys','--to','llvm::msys','-j','1','--db',r/'cdb.json','--owned',src,'--store',d/'st','--patch',d/'p','--summary',d/'s.json','--declared',d/'d.decl','--relative-to',src,'--vfs',d/'v.json'])
    s=json.loads((d/'s.json').read_text()) if (d/'s.json').exists() else {}
    return d,s,q
def one(t):
    n,std=t; r=H/'w'/f'{n}-{std}'; shutil.rmtree(r,ignore_errors=True); src=r/'src'; src.mkdir(parents=True)
    (src/'os.h').write_text(P[n][0]); (src/'m.cpp').write_text(P[n][1]); len(P[n])>2 and (r/'bm.h').write_text(P[n][2])
    (r/'cdb.json').write_text(json.dumps([{'directory':str(src),'file':str(src/'m.cpp'),'arguments':[CC,'-std='+std,'-c',str(src/'m.cpp')]}]))
    out=f'{n} {std} before {vals(src,std,"a")}'; L=[]
    img=None
    for b,slip in B.items():
        d,s,q=run(slip,r,src,std,b); pt=(d/'p').read_text() if (d/'p').exists() else ''
        ch=[l for l in pt.splitlines() if l[:1]=='+' and l[:3]!='+++']
        fr={u['cause'][:60] for u in s.get('frozen_observers',[])}
        rj=[(x.get('reasons'),x.get('causes'),x.get('findings')) for x in (s.get('publication',{}).get('rejected') or [])] if isinstance(s.get('publication'),dict) else ''
        L.append(f'   {b}: exit {q.returncode} stop {s.get("stop_reason")} changed lines {len(ch)} frozen {fr or "-"} rejected {rj}')
        if ch and not img: img=(b,d,s)
        if not s: L.append((q.stdout+q.stderr)[-600:])
    if not img: # a hand image: only the namespace is renamed
        post=r/'post'; post.mkdir()
        (post/'os.h').write_text((src/'os.h').read_text().replace('namespace sys','namespace msys').replace('namespace llvm::sys','namespace llvm::msys')); (post/'m.cpp').write_text((src/'m.cpp').read_text().replace('llvm::sys::','llvm::msys::'))
        src2=r/'pre'; shutil.copytree(src,src2); (r/'cdb2.json').write_text((r/'cdb.json').read_text().replace(str(src),str(src2))); out+=f' after(hand image) {vals(post,std,"b")}'
        (r/'rule').write_text('relocate llvm::sys => llvm :: msys\n')
        for b,slip in B.items():
            st=r/('h'+b); a=['--store',st,'--owned',src2]
            o=sh([slip,'parse','-j','1','--db',r/'cdb2.json',*a]); plan=next((l[5:].strip() for l in o.stdout.splitlines() if l.startswith('plan ')),'?')
            e1=sh([slip,'declare','-j','1','--plan',plan,'--from','rule','--out',b+'.o',*a,'--root','pre','--post','post'],cwd=r)
            e2=sh([slip,'verify','-j','1','--findings','1000','--plan',plan,'--declared',b+'.o','--root','pre','--post','post','--store',st,'--report',b+'.json'],cwd=r)
            L+=rows(r/(b+'.json'),b,e1.stderr+e2.stderr)
    else:
        b0,d0,s0=img; q=r/'post'; shutil.copytree(src,q); a=subprocess.run(['patch','-p0','-s','-d',str(q)],input=(d0/'p').read_text(),capture_output=True,text=True); out+=f' after {vals(q,std,"b")}'+a.stdout
        for b,slip in B.items():
            st=r/('v'+b); o=sh([slip,'parse','-j','1','--db',r/'cdb.json','--store',st,'--owned',src]); plan=next((l[5:].strip() for l in o.stdout.splitlines() if l.startswith('plan ')),'?')
            shutil.copytree(d0/'st/blobs',st/'blobs',dirs_exist_ok=True); shutil.copytree(d0/'st/overlays',st/'overlays',dirs_exist_ok=True)
            e2=sh([slip,'verify','-j','1','--findings','1000','--plan',plan,'--declared',d0/'d.decl','--overlay',s0['overlay'],'--store',st,'--report',r/(b+'.json')]); L+=rows(r/(b+'.json'),b,e2.stderr)
    for x in list(r.rglob('st'))+[r/(x+b) for x in 'hv' for b in B]:
        if x.is_dir(): shutil.rmtree(x)
    return out+'\n'+'\n'.join(L)+'\n'
def rows(f,b,err):
    try: j=json.loads(f.read_text())
    except Exception as x: return [f'   verify {b}: ERR {err[-400:]}']
    o=[f"   verify {b}: {j['verdict']} outcome={j.get('observers',{}).get('verified_by_outcome')} strings={(j.get('strings') or {}).get('changed')}"]
    for g in j['findings']['groups']: o.append(f"      {g['kind']} {g.get('field')} {g.get('reason')} {(g.get('pre') or 'null')[:8]} {(g.get('post') or 'null')[:8]} | {g['name'][-150:]}")
    return o
if __name__=='__main__':
    pick=sys.argv[1:]; T=[(n,s) for n in P if not pick or n in pick for s in('c++17','c++20','c++23')]
    with ThreadPoolExecutor(5) as ex:
        for x in ex.map(one,T): print(x,end='',flush=True)
