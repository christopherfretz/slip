"""carried.py: readers whose skipped-group cause is carried only (no key of theirs matches a rule), and macro ARGUMENTS that select the order, main / (a) / (c)."""
import sys,json,pathlib,shutil,re,subprocess
sys.path.insert(0,'$BUILD/617-scratch'); import ord2 as o
W=pathlib.Path('$BUILD/617-scratch/carried'); W.mkdir(exist_ok=True)
B={'main':'$BUILD/target/main-48cf25e600/release/slip','a':'$BUILD/617-scratch/slip-u2','c':'$BUILD/617-scratch/slip-u4'}
MASK={'owned-macro':('#define OWN 1\n#include "mask.h"\n',[]),'command-line':('#include "mask.h"\n',['-DOWN']),'none':('',[])}
def lay(w,files,std,fl):
    shutil.rmtree(w,ignore_errors=True)
    for n,t in o.RO.items(): p=w/'ro'/n; p.parent.mkdir(parents=True,exist_ok=True); p.write_text(t)
    (w/'s').mkdir(parents=True)
    for n,t in files.items(): (w/'s'/n).write_text(t)
    f=['-std='+std,'-w','-I'+str(w/'ro'),*fl]
    (w/'cdb.json').write_text(json.dumps([{'directory':str(w/'s'),'file':k,'arguments':['clang++',*f,'-c',k]} for k in files if k.endswith('.cpp')])); return f
def val(w,d,f):
    r=[]
    for c in('clang++-19','g++-14'): q=o.sh([c,*f,*sorted((w/d).glob('*.cpp')),'-o',w/'x'],w); r.append('NB '+q.stderr[:80] if q.returncode else str(o.sh([w/'x'],w).returncode))
    return '/'.join(r)
def rows(w):
    j=json.loads((w/'j').read_text()) if (w/'j').exists() else {}
    return ' | '.join(f"{z} {pathlib.Path(y['main']).name} {y.get('reasons')} {y.get('findings')} {y.get('causes')}" for x in j.get('rounds',[])[:1] for z in('rejected','published_not_verified') for y in (x.get('publication') or {}).get(z,[])), f"stop={j.get('stop_reason')} carried={j.get('carried_pending_by_cause')} pins={j.get('policy') and ''}{json.dumps([x.get('pinned_by_class') or x.get('pins_added') for x in j.get('rounds',[])[:1]])} "+str({k:v for k,v in j.items() if k in('refutations','pins_added')})[:200]
# 1. hand pairs: b.cpp names nothing that moves, reads NS
NS=o.M.replace('#define NS legacy\n','#define NS legacy\n#define KEEP 1\n')
for form,inc in(('include','#include STR(NS/parts.h)\n'),('same',o.AB)):
  for k,(mask,fl) in MASK.items():
    for std in('c++20','c++23'):
      w=W/f'hand-{form}-{k}-{std}'
      f=lay(w,{'ns.h':'#pragma once\n'+NS,'a.cpp':'#include "ns.h"\nnamespace NS { int f() { return 0; } }\nint g() { return legacy::f(); }\n','b.cpp':'#include "ns.h"\n'+inc+mask+'int g();\nint main() { return n + g(); }\n'},std,fl)
      shutil.copytree(w/'s',w/'t')
      for x in(w/'t').iterdir(): x.write_text(x.read_text().replace('NS legacy','NS acme').replace('legacy::f','acme::f'))
      out=[val(w,'s',f)+'->'+val(w,'t',f)]
      for tag,S in B.items():
        st=f'st-{tag}'; (w/'rule').write_text('relocate legacy => ::acme\n')
        q=o.sh([S,'parse','-j','1','--db','cdb.json','--store',st,'--owned','s','--readonly','ro'],w); plan=next((l[5:].strip() for l in q.stdout.splitlines() if l.startswith('plan ')),'?')
        a=o.sh([S,'declare','-j','1','--plan',plan,'--from','rule','--out','d','--store',st,'--owned','s','--readonly','ro','--root','s','--post','t'],w)
        b=o.sh([S,'verify','-j','1','--findings','1000','--plan',plan,'--declared','d','--root','s','--post','t','--store',st,'--report','r.json'],w)
        if not (w/'r.json').exists(): out.append(tag+' NOREPORT '+a.stderr[-200:]+b.stderr[-200:]); continue
        j=json.loads((w/'r.json').read_text()); (w/'r.json').unlink()
        out.append(tag+': '+j['verdict']+' '+('; '.join(' '.join(str(g[x]) for x in('kind','name','cause') if g.get(x)) for g in j['findings'].get('groups',[])) or 'no finding')+(' +sec44' if 'ownership_pending' in json.dumps(j) else ''))
      print(f'HAND {form} {k} {std}',' || '.join(out),flush=True)
# 2. macro arguments through migrate run
RO2={'arg.h':''}
DEFP='#define G_legacy A a; B b;\n#define G_acme B b; A a;\n'
AC='#include "n.h"\nstruct A { A() { if (!n) n = 7; } };\nstruct B { B() { if (!n) n = 50; } };\n'
F={'arg-paste':AC+DEFP+'#define DEF(ns) G_##ns namespace ns { inline int f() { return n; } }\nDEF(legacy)\nint main() { return legacy::f(); }\n',
'arg-paste-use':AC+DEFP+'namespace legacy { inline int f() { return n; } }\n#define DEF(ns) G_##ns int h() { return ns::f(); }\nDEF(legacy)\nint main() { return h(); }\n',
'arg-string-priority':AC+'namespace legacy { inline int f() { return n; } }\n#define DEF(ns) B b __attribute__((init_priority(200))); A a __attribute__((init_priority(205 - sizeof(#ns)))); int h() { return ns::f(); }\nDEF(legacy)\nint main() { return h(); }\n',
'arg-string-cond':AC+'namespace legacy { inline int f() { return n; } }\ntemplate<int N> struct P { static int v; }; template<int N> int P<N>::v = 0;\n#define DEF(ns) template<bool> struct Q { A x; B y; }; template<> struct Q<false> { B y; A x; }; Q<(sizeof(#ns) > 5)> q; int h() { return ns::f(); }\nDEF(legacy)\nint main() { return h(); }\n'}
for n,t in F.items():
  for k,(mask,fl) in MASK.items():
    for std in('c++20','c++23'):
      for m in('ord','lad'):
        out=[]
        for tag,S in B.items():
          w=W/f'{n}-{k}-{std}-{m}-{tag}'; f=lay(w,{'m.cpp':mask+t},std,fl)
          q=o.sh([S,'migrate','run','--closed-world','--db','cdb.json','--from','legacy','--to','acme','--owned','s','--readonly','ro','--store','st','-j','1','--patch','p','--summary','j','--relative-to','s',*(['--site-ladders'] if m=='lad' else [])],w)
          p=(w/'p').read_text() if (w/'p').exists() else ''; r='nothing'
          if p.strip(): shutil.copytree(w/'s',w/'i'); subprocess.run(['patch','-p0','-s','-d',w/'i'],input=p,text=True); r='PUB '+val(w,'i',f)
          if tag=='main': out.append(val(w,'s',f))
          x,y=rows(w); out.append(f'{tag}: {r} {x if tag=="c" else ""} {y if tag=="c" else ""} {q.stderr[-150:] if q.returncode else ""}')
        print(f'RUN {n} {k} {std} {m}',' || '.join(out)[:900],flush=True)
print('DONE')
