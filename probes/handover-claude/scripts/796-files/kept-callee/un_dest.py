# un_run.py with more programs: a dependent call whose kept callee stands in the destination
import sys; sys.path.insert(0,'$BUILD/unobs/p'); from programs import P
D0='#pragma once\nnamespace neu { struct Dep { int n; }; }\nnamespace neu { inline int only(char) { return 2; } }\n'
GEN='template <class T> T take(T &t) { return t; }'
S='#pragma once\nnamespace old { struct S { int n; }; }\n'
OPT='#pragma once\n#include "dep.h"\n#include "s.h"\nnamespace old { template <class T> struct Opt { T v; Opt(T &&y) : v(neu::take(y)) {} int get() const { return v.n; } }; }\n'
M='#include "opt.h"\nint two();\nint main() { old::S s{3}; return s.n - 3 + two(); }\n'
def two(kinc,plan): 
    u='' if plan else 'using neu::Dep; '
    return '#include "dep.h"\n#include "s.h"\n'+kinc+'#include "opt.h"\nnamespace old { %sinline int only(char) { return 1; } }\nint two() { old::S s{3}; old::Opt<old::S> o(static_cast<old::S &&>(s)); return o.get() + neu::Dep{3}.n + old::only(\'a\'); }\n'%u
Q={}
for plan in (0,1):
    p='-plan' if plan else ''
    dep=D0+'namespace neu { %s }\n'%GEN
    Q['kept-right'+p]={'files':{'dep.h':dep,'s.h':S,'opt.h':OPT,'m.cpp':M,'two.cpp':two('',plan)}}
    # own overload that the kept call prefers once it stands in the destination
    Q['kept-over'+p]={'files':{'dep.h':dep,'s.h':S,'k.h':'#pragma once\n#include "s.h"\nnamespace old { inline S take(S &s) { return S{s.n + 40}; } }\n','opt.h':OPT,'m.cpp':M,'two.cpp':two('#include "k.h"\n',plan)}}
    # one callee before and one after, another one: a direct member of the destination hides what a using-directive gave
    hid=D0+'namespace oth { %s }\nnamespace neu { using namespace oth; }\n'%GEN
    Q['kept-hide'+p]={'files':{'dep.h':hid,'s.h':S,'k.h':'#pragma once\nnamespace old { template <class T> T take(T &t) { return T{t.n + 40}; } }\n','opt.h':OPT,'m.cpp':M,'two.cpp':two('#include "k.h"\n',plan)}}

# as in the real run: Opt and S stay (the destination has its own), X moves, one reader reads no mover. The file of the call is not edited.
DR=D0.replace('inline int only(char) { return 2; }','struct S { int q; }; template <class T> struct Opt { int q; };')
XR='#pragma once\n#include "s.h"\nnamespace old { struct X { int n; }; %s }\n'
TR='#include "dep.h"\n#include "x.h"\n#include "opt.h"\nint two() { old::S s{3}; old::Opt<old::S> o(static_cast<old::S &&>(s)); return o.get() + old::X{0}.n; }\n'
for n,own,dep in (('real-right','',DR+'namespace neu { %s }\n'%GEN),
                  ('real-over','inline S take(S &s) { return S{s.n + 40}; }',DR+'namespace neu { %s }\n'%GEN),
                  ('real-hide','template <class T> T take(T &t) { return T{t.n + 40}; }',DR+'namespace oth { %s }\nnamespace neu { using namespace oth; }\n'%GEN)):
    Q[n]={'files':{'dep.h':dep,'s.h':S,'x.h':XR%own,'opt.h':OPT,'m.cpp':M,'two.cpp':TR}}

# controls: the callee in neither root; the first reader reads a mover too
Q['ctl-neither']={'files':dict(Q['real-right']['files'],**{'dep.h':DR+'namespace oth { %s }\n'%GEN,'opt.h':OPT.replace('neu::take','oth::take')})}
Q['ctl-mover']={'files':dict(Q['real-right']['files'],**{'m.cpp':'#include "x.h"\n'+M})}
Q['ctl-nocall']={'files':dict(Q['real-right']['files'],**{'opt.h':OPT.replace('neu::take(y)','y')})}

# the wrong twins with nobody instantiating Opt: only the template's own lookup changes; and with a second place of the same file that all readers answer for
NI=TR.replace('old::Opt<old::S> o(static_cast<old::S &&>(s)); return o.get()','return s.n')
for n in ('real-right','real-over','real-hide'): Q[n+'-noinst']={'files':dict(Q[n]['files'],**{'two.cpp':NI})}
SL=OPT.replace('namespace old {','namespace old { using D_ = neu::Dep;',1)
for n in ('real-right','real-over','real-hide'): Q[n+'-slot']={'files':dict(Q[n]['files'],**{'opt.h':SL})}

# exactly as in the real run: a second, resolved call of the destination in the same unedited file, which every reader answers for
for n in ('real-right','real-over','real-hide','real-over-noinst'):
    f=Q[n]['files']; Q[n.replace('real','exact')]={'files':dict(f,**{'opt.h':OPT.replace('return v.n;','return v.n + neu::fix(false);'),'dep.h':f['dep.h'].replace('namespace neu { struct S','namespace neu { inline int fix(bool) { return 0; } struct S')})}
P.update(Q)
import re,subprocess
def hand(n,std):   # everything of old moved to neu, by text; `only` and the using-declaration left out as they collide
    import os,shutil
    d='$BUILD/f7/hv/w-hand/%s-%s'%(n,std); shutil.rmtree(d,ignore_errors=True); os.makedirs(d); r=[]
    for f,t in P[n]['files'].items():
        if n.startswith(('real-','exact-')):
            t=t.replace('namespace old { struct X','namespace neu { using old::S; struct X').replace('old::X','neu::X') if 0 else t.replace('namespace old { struct X { int n; }; ','namespace neu { struct X { int n; }; } namespace old {} namespace neu { using S_ = old::S; ').replace('S take(S &s) { return S{','S_ take(S_ &s) { return S_{').replace('old::X','neu::X')
            open(d+'/'+f,'w').write(t); continue
        t=t.replace('using neu::Dep; inline int only(char) { return 1; }','').replace('inline int only(char) { return 1; }','') if f!='dep.h' else t
        t=t.replace("old::only('a')",'1'); open(d+'/'+f,'w').write(re.sub(r'\bold\b','neu',t))
    for cc in('g++-13','clang++-19'):
        p=subprocess.run([cc,'-std=c++'+std,'m.cpp','two.cpp','-o','x'],cwd=d,capture_output=True,text=True); r.append(subprocess.run([d+'/x']).returncode if p.returncode==0 else 'no-build:'+(re.findall('error: (.*)',p.stderr) or ['?'])[0][:80])
    return r
if '--hand' in sys.argv:
    for n in Q:
        for s in('17','20','23'): print('hand-moved',n,'c++'+s,hand(n,s))
    sys.exit()
exec(open('$BUILD/f7/hv/un_run.py').read())
