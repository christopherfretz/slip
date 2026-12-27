#!/usr/bin/env python3
"""programs.py <tags> [case ...]: runs the alias programs through `slip migrate run`.

<tags> is `new`, `main` or `main,new`. The binaries are named by SLIP_NEW and SLIP_MAIN, and
ALIAS_WORK names a directory of its own for the output, which the script empties case by case.
Prints for each case and mode: exit code, stop reason, number of movers, and the value of the
result built with clang++-19 (`-` where nothing is published). Default: all cases, C++20.
The driver in the database decides the level: clang++-19 is 19, g++-13 is 22.
"""
import json,os,shutil,subprocess,sys
O='#pragma once\nnamespace legacy::out { inline int o1() { return 1; } inline int o2() { return 2; } struct O { int v; }; }\n'
C='#include "o.h"\nint c() { return legacy::out::o1() + legacy::out::o2() + legacy::out::O{1}.v; }\n'
P='#pragma once\n'; H=P+'namespace legacy::in { inline int f() { return 7; } }\n'
D=P+'namespace legacy::in { inline int d() { return 7; } }\n'
K='template <class T> struct B { int v = 7; };'
def spec(member,special,value): return {'h.h':P+'namespace legacy::in { %s }\n'%member,'m.cpp':'#include "h.h"\nnamespace L = legacy::in;\n%s\nint main() { return %s; }\n'%(special,value)}
S={
'unseen':{'dep/d.h':D,'h.h':H,'al.h':P+'#include "dep/d.h"\nnamespace L = legacy::in;\n','b.cpp':'#include "al.h"\n','m.cpp':'#include "h.h"\n#include "al.h"\nint main() { return L::f(); }\n'},
'empty':{'al.h':P+'namespace legacy::in { inline int st() { return 7; } }\nnamespace legacy::in { }\nnamespace L = legacy::in;\n','m.h':H,'b.cpp':'#include "al.h"\nint t() { return 7; }\n','m.cpp':'#include "al.h"\n#include "m.h"\nint t();\nint main() { return L::f() == 7 ? t() : 1; }\n','policy':'stay legacy::in::st()\n'},
'sclass':spec(K,'template <> struct L::B<char> { int v = 7; };','L::B<char>{}.v'),
'spartial':spec(K,'template <class T> struct L::B<T*> { int v = 7; };','L::B<int*>{}.v'),
'sfunc':spec('template <class T> int g(T) { return 3; }','template <> int L::g<char>(char) { return 7; }',"L::g('a')"),
'svar':spec('template <class T> constexpr int g = 3;','template <> constexpr int L::g<char> = 7;','L::g<char>'),
'inline':{'h.h':P+'namespace legacy::in { inline namespace v1 { namespace w { inline int f() { return 7; } } } }\n','m.cpp':'#include "h.h"\nnamespace L = legacy::in::w;\nint main() { return L::f(); }\n'},
}
_K=K
S['dirspec']={'h.h':P+'namespace legacy::in { %s }\n'%_K,'m.cpp':'#include "h.h"\nusing namespace legacy;\ntemplate <> struct in::B<char> { int v = 7; };\nint main() { return in::B<char>{}.v; }\n'}
S['diralias']={'h.h':P+'namespace legacy::in { %s }\n'%_K,'m.cpp':'#include "h.h"\nusing namespace legacy;\nnamespace L = in;\ntemplate <> struct L::B<char> { int v = 7; };\nint main() { return L::B<char>{}.v; }\n'}
S['chain']={'h.h':P+'namespace legacy::in { %s }\n'%_K,'m.cpp':'#include "h.h"\nnamespace L = legacy;\nnamespace L2 = L::in;\ntemplate <> struct L2::B<char> { int v = 7; };\nint main() { return L2::B<char>{}.v; }\n'}
S['halias']={'h.h':P+'namespace legacy::in { %s }\nnamespace L = legacy::in;\n'%_K,'m.cpp':'#include "h.h"\ntemplate <> struct L::B<char> { int v = 7; };\nint main() { return L::B<char>{}.v; }\n','n.cpp':'#include "h.h"\nint n() { return L::B<int>{}.v; }\n'}
S['f13']={'dep/d.h':P+'namespace acme { namespace L { inline int f() { return 50; } } }\n','h.h':H,'m.cpp':'#include "dep/d.h"\n#include "h.h"\nnamespace L { inline int f() { return 7; } }\nusing namespace legacy;\nint main() { return L::f(); }\n'}
S['macro']={**S['unseen'],'al.h':P+'#include "dep/d.h"\n#define AL(n, t) namespace n = t\nAL(L, legacy::in);\n'}
S['movefn']={**S['unseen'],'b.cpp':'#include "al.h"\nnamespace legacy::zz { int g() { return L::d(); } }\n'}
U=S['unseen']
S['many']={**U,'h.h':P+'namespace legacy::in { inline int a() { return 1; } inline int f() { return 7; } inline int z() { return 3; } }\n','m.cpp':'#include "h.h"\n#include "al.h"\nint main() { return L::f() + L::z() - 3; }\n'}
S['two']={**U,'al.h':P+'#include "dep/d.h"\n#include "k.h"\nnamespace L = legacy::in;\nnamespace K = legacy::kk;\n','k.h':P+'namespace legacy::kk { inline int k() { return 3; } }\n','m.cpp':'#include "h.h"\n#include "al.h"\nint main() { return L::f() + K::k() - 3; }\n'}
S['bmoves']={**U,'b.cpp':'#include "al.h"\nnamespace legacy::zz { int g() { return L::d(); } int h() { return 1; } }\n','policy':''}
S['stayt']={**S['sclass'],'policy':'stay legacy::in::B\n'}
S['pstayt']={**S['sclass'],'m.cpp':S['sclass']['m.cpp'].replace('namespace L = legacy::in;\n','').replace('L::','legacy::in::'),'policy':'stay legacy::in::B\n'}
S['smem']=spec('template <class T> struct B { int m() { return 3; } };','template <> int L::B<char>::m() { return 7; }','L::B<char>{}.m()')
S['smem2']=spec(_K,'template <> struct L::B<char> { int v = 7; int m(); };\nint L::B<char>::m() { return v; }','L::B<char>{}.m()')
S['unused']={'h.h':S['inline']['h.h'],'m.cpp':'#include "h.h"\nnamespace L = legacy::in::w;\nint main() { return legacy::in::w::f(); }\n'}
S['inleg']={'h.h':P+'namespace legacy { inline namespace in { namespace w { inline int f() { return 7; } } } }\n','m.cpp':'#include "h.h"\nnamespace L = legacy::w;\nint main() { return L::f(); }\n'}
def raw(special,value,member=_K): return {'h.h':P+'namespace legacy::in { %s }\n'%member,'m.cpp':'#include "h.h"\n%s\nint main() { return %s; }\n'%(special,value)}
S['uq']=raw('namespace q { using legacy::in::B; }\ntemplate <> struct q::B<char> { int v = 7; };','q::B<char>{}.v')
S['dq']=raw('namespace q { using namespace legacy::in; }\ntemplate <> struct q::B<char> { int v = 7; };','q::B<char>{}.v')
_M='template <class T> struct M { int m() { return 3; } template <class U> struct N { int v = 3; }; };'
S['um']=raw('using legacy::in::M;\ntemplate <> int M<char>::m() { return 7; }','M<char>{}.m()',_M)
S['un']=raw('using legacy::in::M;\ntemplate <> template <> struct M<char>::N<int> { int v = 7; };','M<char>::N<int>{}.v',_M)
S['tm']=raw('using MC = legacy::in::M<char>;\ntemplate <> int MC::m() { return 7; }','MC{}.m()',_M)
S['pn']=raw('template <> template <> struct legacy::in::M<char>::N<int> { int v = 7; };','legacy::in::M<char>::N<int>{}.v',_M)
S['nest']=raw('namespace legacy { template <> struct in::B<char> { int v = 7; }; }','legacy::in::B<char>{}.v')
for k in ('sclass','spartial','sfunc','svar','smem','smem2'):
    S['p'+k[1:]]={a:b.replace('namespace L = legacy::in;\n','').replace('L::','legacy::in::') for a,b in S[k].items()}
S['ei']=raw('template struct legacy::in::B<char>;','legacy::in::B<char>{}.v')
S['eiq']=raw('namespace q { using legacy::in::B; }\ntemplate struct q::B<char>;','legacy::in::B<char>{}.v')
S['eid']=raw('using namespace legacy;\ntemplate struct in::B<char>;','in::B<char>{}.v')
S['spdecl']=raw('namespace q { using legacy::in::B; }\ntemplate <> struct legacy::in::B<char>;\ntemplate <> struct q::B<char> { int v = 7; };','q::B<char>{}.v')
_L=P+'namespace L = legacy::in;\n'
S['f3']={'dep/d.h':D,'h.h':H,'r1.h':_L,'r2.h':_L,'m.cpp':'#include "dep/d.h"\n#include "h.h"\n#include "r1.h"\n#include "r2.h"\nint main() { return L::f(); }\n'}
S['f5']={'h.h':H,'m.cpp':'#include "h.h"\nnamespace legacy { namespace L = in; }\nint main() { using namespace legacy::L; return f(); }\n'}
S['limu']={**S['empty'],'policy':'stay legacy::in::st()\n'}
S['chst']={'h.h':H,'m.cpp':'#include "h.h"\nnamespace L = legacy::in;\nnamespace M = L;\nnamespace legacy::app { int z() { using namespace M; return f(); } }\nint main() { return legacy::app::z(); }\n','policy':'stay legacy::app::z()\n'}
_OW='#pragma once\nnamespace legacy::in { struct A { int v = 7; }; inline int f() { return 7; } inline int g(A a) { return a.v; } }\n'
_PT='#pragma once\nnamespace legacy::in { struct D { int v = 7; }; inline int d() { return 7; } }\n'
def lim(main,dep=''): return {'dep/d.h':dep,'h.h':_OW,'m.cpp':'#include "dep/d.h"\n#include "h.h"\n'+main}
_U='int main() { return L::f(); }\n'
S['mtarget']=lim('#define NS legacy::in\nnamespace L = NS;\n'+_U)
S['mbody']=lim('#define AL namespace L = legacy::in;\nAL\n'+_U)
S['depend']=lim('namespace L = legacy::in;\ntemplate <class T> int t(T x) { return L::g(x); }\nint main() { return t(legacy::in::D{}) == 7 ? t(legacy::in::A{}) : 1; }\n',_PT+'namespace legacy::in { inline int g(D a) { return a.v; } }\n')
S['ldir']=lim('namespace L = legacy::in;\nusing namespace L;\nint main() { return f(); }\n',_PT)
S['early']={'dep/d.h':_PT,'h.h':_OW,'al.h':P+'#include "dep/d.h"\nnamespace L = legacy::in;\n','m.cpp':'#include "al.h"\n#include "h.h"\n'+_U}
_O='#pragma once\nnamespace legacy { namespace in { inline int f() { return 7; } }\nnamespace sub { namespace in { inline int f() { return 7; } } } }\nnamespace app { namespace legacy { namespace in { inline int f() { return 7; } } } }\n'
_I='namespace L = legacy::in;\ninline int u() { return L::f(); }\n'
S['oline']={'h.h':_O,'al.inc':_I,'m.cpp':'#include "h.h"\nnamespace one {\n#include "al.inc"\n}\nint t();\nint main() { return one::u() == 7 ? t() : 1; }\n','b.cpp':'#include "h.h"\nnamespace app {\n#include "al.inc"\n}\nint t() { return app::u(); }\n'}
S['oone']={'h.h':_O,'al.inc':_I,'m.cpp':'#include "h.h"\nnamespace one {\n#include "al.inc"\n}\nnamespace app {\n#include "al.inc"\n}\nint main() { return one::u() == 7 ? app::u() : 1; }\n'}
# wrong twins: w* the alias is refuted elsewhere (as unseen), v* the name's qualifier is a read-only macro
for k in ('sclass','spartial','sfunc','svar'):
    m=S[k]['m.cpp']
    S['w'+k[1:]]={'dep/d.h':D,'h.h':S[k]['h.h'],'al.h':P+'#include "dep/d.h"\nnamespace L = legacy::in;\n','b.cpp':'#include "al.h"\n','m.cpp':m.replace('namespace L = legacy::in;\n','#include "al.h"\n')}
    S['v'+k[1:]]={'dep/d.h':P+'#define IN legacy::in\n','h.h':S[k]['h.h'],'m.cpp':m.replace('namespace L = legacy::in;\n','#include "dep/d.h"\n').replace('L::','IN::')}
M={'lad':['--site-ladders'],'ord':[],'eng':['--judged-control','--judge-rounds','40']}

def work():
    return os.path.join(os.path.abspath(os.environ['ALIAS_WORK']), 'alias-programs')

def write(case, d):
    """The sources of a case below `d`; returns the units and the policy."""
    os.makedirs(d + '/dep')
    files = {'o.h': O, 'c.cpp': C, **S[case]}
    policy = files.pop('policy', '')
    for f, t in files.items():
        with open(f'{d}/{f}', 'w') as out: out.write(t)
    return [f for f in files if f.endswith('.cpp')], policy

def value(cc, std, units, d, exe):
    """Builds the units in `d` and returns the program's exit code, or why there is none."""
    b = subprocess.run([cc, '-std=' + std, *units, '-o', exe], cwd=d, capture_output=True, text=True)
    if b.returncode: return 'NOBUILD ' + b.stderr[:200].replace('\n', ' ')
    return str(subprocess.run([exe]).returncode)

def go(tag, case, mode, std='c++20', driver='clang++-19'):
    """One run. Returns its directory, whether it published a change, the units and a line."""
    d = f'{work()}/{tag}-{driver}-{std}-{case}-{mode}'
    shutil.rmtree(d, ignore_errors=True)
    us, policy = write(case, d + '/s')
    with open(d + '/pol', 'w') as out: out.write(policy)
    with open(d + '/cdb.json', 'w') as out:
        json.dump([dict(directory=d + '/s', file=f'{d}/s/{f}', arguments=[driver, '-std=' + std, '-c', f'{d}/s/{f}']) for f in us], out)
    slip = os.environ['SLIP_' + tag.upper()]
    a = [slip, 'migrate', 'run', '--from', 'legacy', '--to', 'acme', '-j', '2', '--closed-world', '--db', d + '/cdb.json',
         '--owned', d + '/s', '--readonly', d + '/s/dep', '--policy', d + '/pol', '--store', d + '/st', '--summary', d + '/sum',
         '--relative-to', d + '/s', '--patch', d + '/p', *M[mode]]
    r = subprocess.run(a, env={**os.environ, 'SLIP_HARNESS': '1'}, capture_output=True, text=True)
    with open(d + '/log', 'w') as out: out.write(r.stdout + r.stderr)
    shutil.rmtree(d + '/st', ignore_errors=True)
    head = f'{case:9}{mode} {tag}: exit {r.returncode}'
    try:
        with open(d + '/sum') as f: s = json.load(f)
    except (OSError, ValueError):
        return d, False, us, f'{head} NO SUMMARY ' + (r.stderr.strip().splitlines() or [''])[-1][:170]
    published = os.path.exists(d + '/p') and os.path.getsize(d + '/p') > 0
    if published: subprocess.run(['patch', '-s', '-p0', '-d', d + '/s', '-i', d + '/p'], check=True)
    movers = (s.get('stayer_census') or {}).get('movers')
    return d, published, us, f'{head} {s.get("stop_reason")} movers {movers}'

if __name__ == '__main__':
    if len(sys.argv) < 2: sys.exit(__doc__)
    for c in sys.argv[2:] or list(S):
        for m in M:
            for t in sys.argv[1].split(','):
                d, published, us, line = go(t, c, m)
                print(line, 'value', value('clang++-19', 'c++20', us, d + '/s', d + '/x') if published else '-', flush=True)
