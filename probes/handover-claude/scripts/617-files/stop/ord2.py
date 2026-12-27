"""ord.py <tag=slip>...: wrong twins for an <order> finding that has one of the two ownership causes only."""
import json,os,pathlib,re,shutil,subprocess,sys
from concurrent.futures import ThreadPoolExecutor as T
W=pathlib.Path('$BUILD/617-scratch/ord4'); ENV={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','JOBSERVER_FIFO','SLIP_JOBSERVER_FIFO')}; ENV['SLIP_HARNESS']='1'
sh=lambda c,w: subprocess.run(['nice','-n','10','timeout','300',*map(str,c)],cwd=w,capture_output=True,text=True,env=ENV)
RO={'n.h':'#pragma once\ninline int n = 0;\n','a.h':'#pragma once\n#include "n.h"\nstruct A { A() { if (!n) n = 7; } };\ninline A a;\n','b.h':'#pragma once\n#include "n.h"\nstruct B { B() { if (!n) n = 50; } };\ninline B b;\n',
'legacy/parts.h':'#include "../a.h"\n#include "../b.h"\n','acme/parts.h':'#include "../b.h"\n#include "../a.h"\n','legacy/here.h':'\n',
'mask.h':'#pragma once\n#ifndef OWN\n#include "missing.h"\n#endif\n','has.h':'#pragma once\n#define HAS_legacy 1\n#define HAS_acme 0\n',
'flip.h':'#pragma once\n#define acme 1\n#if NS\n#include "b.h"\n#include "a.h"\n#else\n#include "a.h"\n#include "b.h"\n#endif\n#undef acme\n',
'comp.h':'#include STR(NS/parts.h)\n','pick.h':'#if CAT(HAS_, NS)\n#include "a.h"\n#include "b.h"\n#else\n#include "b.h"\n#include "a.h"\n#endif\n'}
M='#define NS legacy\n#define STR_(x) #x\n#define STR(x) STR_(x)\n#define CAT_(x, y) x##y\n#define CAT(x, y) CAT_(x, y)\n'
E='namespace NS { inline int f() { return n; } }\nint main() { return legacy::f(); }\n'
AB='#include "a.h"\n#include "b.h"\n'; BA='#include "b.h"\n#include "a.h"\n'
S={'macro-in-if':'#define acme 1\n#if NS\n'+BA+'#else\n'+AB+'#endif\n#undef acme\n','macro-in-if-of-dep':'#include "flip.h"\n'}
S0={'include':'#include STR(NS/parts.h)\n','paste':'#include "has.h"\n#if CAT(HAS_, NS)\n'+AB+'#else\n'+BA+'#endif\n','has-include':'#if __has_include(STR(NS/here.h))\n'+AB+'#else\n'+BA+'#endif\n',
'include-in-dep':'#include "comp.h"\n','paste-in-dep':'#include "has.h"\n#include "pick.h"\n','same-order':AB}
K={'none':('',[]),'owned-macro':('#define OWN 1\n#include "mask.h"\n',[]),'command-line':('#include "mask.h"\n',['-DOWN'])}
def one(a):
    s,k,std,(tag,slip),m=a; mask,fl=K[k]; w=W/f'{s}.{k}.{std}.{tag}.{m}'; shutil.rmtree(w,ignore_errors=True); (w/'s').mkdir(parents=True)
    for n,t in RO.items(): p=w/'ro'/n; p.parent.mkdir(parents=True,exist_ok=True); p.write_text(t)
    (w/'s/m.cpp').write_text(M+S[s]+mask+E); f=['-std='+std,'-w','-I'+str(w/'ro'),*fl]
    def val(d):
        r=[]
        for c in('clang++-19','g++-14'): q=sh([c,*f,d/'m.cpp','-o',w/'x'],w); r.append('NB' if q.returncode else str(sh([w/'x'],w).returncode))
        return '/'.join(r)
    (w/'cdb.json').write_text(json.dumps([{'directory':str(w/'s'),'file':'m.cpp','arguments':['clang++',*f,'-c','m.cpp']}]))
    q=sh([slip,'migrate','run','--closed-world','--db','cdb.json','--from','legacy','--to','acme','--owned','s','--readonly','ro','--store','st','-j','1','--patch','p','--summary','j','--relative-to','s',*(['--site-ladders'] if m=='lad' else [])],w)
    j=json.loads((w/'j').read_text()) if (w/'j').exists() else {}; p=(w/'p').read_text() if (w/'p').exists() else ''; r='nothing'
    if p.strip(): shutil.copytree(w/'s',w/'i'); subprocess.run(['patch','-p0','-s','-d',w/'i'],input=p,text=True); r='PUBLISHED '+val(w/'i')
    (w/'h').mkdir(); (w/'h/m.cpp').write_text((w/'s/m.cpp').read_text().replace('NS legacy','NS acme').replace('legacy::f','acme::f'))
    rj=[(y.get('reasons'),y.get('findings'),y.get('causes')) for x in j.get('rounds',[])[:1] for z in('rejected','published_not_verified') for y in (x.get('publication') or {}).get(z,[])]
    return f'{s:15} {k:13} {std} {tag:5} {m}: {val(w/"s")} hand {val(w/"h")} -> {r:16} stop={j.get("stop_reason")} edits_refused={sorted((j.get("refusals") or {}))[:3]} {rj} {q.stderr[-160:] if q.returncode else ""}'
if __name__=='__main__':
    B=[a.split('=',1) for a in sys.argv[1:]]; J=[(s,k,std,b,m) for s in S for k in K for std in('c++17','c++23') for b in B for m in('ord','lad')]
    with T(5) as e:
        for r in e.map(one,J): print(r,flush=True)
    print('DONE')
