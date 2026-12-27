import subprocess,json,pathlib,shutil,os
S='$BUILD/target/main-01ba21a98e/release/slip'
BITS="namespace legacy { struct Bits { unsigned width; }; }\n"
H='#include "bits.h"\nnamespace {\nusing namespace legacy;\ntemplate<class F> void each(unsigned n, F f) { f(Bits{n}); }\n}\n'
OLD="namespace legacy { int spare(); }\n"
USE="int main() { unsigned r = 0; each(7, [&](Bits b) { r = b.width; }); return r; }\n"
A='#include "shared.h"\n#include "dep/old.h"\n'; B='#include "dep/old.h"\n#include "shared.h"\n'
oldv="namespace legacy { inline int spare() { return 3; } }\n"
use2="int main() { unsigned r = 0; each(7, [&](Bits b) { r = b.width; }); return r + spare(); }\n"
P={
'late':(H,OLD,{'m.cpp':A+USE}),
'late, old name used':(H,oldv,{'m.cpp':A+use2}),
'named ns':(H.replace('namespace {','namespace detail {'),OLD,{'m.cpp':A+USE.replace('each(','detail::each(').replace('Bits b','legacy::Bits b')}),
'two readers, both orders':(H,OLD,{'m.cpp':A+USE,'b.cpp':B+'int other() { unsigned r = 0; each(7, [&](Bits b) { r = b.width; }); return r; }\n'}),
'two readers, old name used':(H,oldv,{'m.cpp':A+use2,'b.cpp':B+'int other() { unsigned r = 0; each(7, [&](Bits b) { r = b.width; }); return r + spare(); }\n'}),
'file scope':('#include "bits.h"\nusing namespace legacy;\ntemplate<class F> void each(unsigned n, F f) { f(Bits{n}); }\n',oldv,{'m.cpp':A+use2}),
}
M={'engine':['--judged-control','--judge-rounds','40'],'ladders':['--site-ladders','--judge-rounds','10'],'ordinary':[]}
def val(q,c,s,f):
    r=subprocess.run([c,'-w','-std=c++'+s,'-I.',*f,'-o','x'],cwd=q,capture_output=True,text=True)
    return 'nb' if r.returncode else str(subprocess.run(['./x'],cwd=q).returncode)
for n,(h,o,f) in P.items():
  for s in ('17','23'):
    for mn,mf in M.items():
        w=pathlib.Path('$BUILD/scratch/w560/w'); shutil.rmtree(w,ignore_errors=True); q=w/'src'; (q/'dep').mkdir(parents=True)
        (q/'bits.h').write_text('#pragma once\n'+BITS); (q/'shared.h').write_text('#pragma once\n'+h); (q/'dep/old.h').write_text('#pragma once\n'+o); (w/'policy').write_text('')
        for k,v in f.items(): (q/k).write_text(v)
        a=[val(q,c,s,f) for c in ('clang++-19','g++-13')]
        (w/'cdb.json').write_text(json.dumps([dict(directory=str(q),file=str(q/k),arguments=['clang++-19','-std=c++'+s,'-I'+str(q),'-c',str(q/k)]) for k in f]))
        subprocess.run([S,'migrate','run','--closed-world','--from','legacy','--to','acme','-j','1',*mf,'--db',str(w/'cdb.json'),'--owned',str(q),'--readonly',str(q/'dep'),'--store',str(w/'st'),'--policy',str(w/'policy'),'--patch',str(w/'p'),'--summary',str(w/'q'),'--relative-to',str(q)],capture_output=True,text=True,env={**os.environ,'SLIP_HARNESS':'1'})
        try: d=json.loads((w/'q').read_text()); st=d.get('stop_reason'); 
        except Exception: st='NO SUMMARY'
        pt=(w/'p').read_text() if (w/'p').exists() else ''
        if pt.strip():
            subprocess.run(['patch','-p0','-s','-i',str(w/'p')],cwd=q); b=[val(q,c,s,f) for c in ('clang++-19','g++-13')]
            ln=[l for l in pt.splitlines() if l.startswith('+') and 'using namespace' in l]
            print(f"{n} | c++{s} | {mn}: PUBLISHED {'/'.join(a)} -> {'/'.join(b)} {st} | {ln}",flush=True)
        else: print(f"{n} | c++{s} | {mn}: nothing {'/'.join(a)} {st} pins={d.get('pins_added')}",flush=True)
