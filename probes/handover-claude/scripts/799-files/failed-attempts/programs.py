"""Programs with a failed match that misses a place (WP-799): marked (the mark `unrecorded-selection` stands
beside the listed places) and unmarked (a member access as the first use, the same in both classes, hides the mark).
usage: programs.py <empty dir> <kiln>   writes each program (s = as it is, h = moved by hand) and dumps the places of its keys."""
import os,subprocess,sys
W,K=os.path.abspath(sys.argv[1]),sys.argv[2]
LOC='#pragma once\nnamespace old { struct Loc { int v = 3; }; }\n'
def dep(probe): return '#pragma once\nnamespace neu { struct Taken { int v = 1; }; '+probe+' }\n'
TAKES='template <class T> inline int probe(const T &) { return 1; }'
OTHER='template <class T> inline int probe(const T &, int) { return 1; }'
T='''#include "dep/dep.h"
#include "loc.h"
template <class T, class = void> struct S { int same() { return 1; } static const int v = 0; template <class U> static int g(U) { return S<U>::v; } friend int adl(S &) { return 0; } };
template <class T> struct S<T, decltype((void)probe(T()))> { int same() { return 1; } static const int v = 7; template <class U> static int g(U) { return S<U>::v; } friend int adl(S &) { return 7; } };
'''
F='int f1() { return sizeof(S<old::Loc>); }\n'
A='int f2(S<old::Loc> &t) { return adl(t); }\n'
U='int u(S<old::Loc> &s) { return s.same(); }\n'
P={'expl_value':(TAKES,T+F+'template struct S<old::Loc>;\nint main() { return S<old::Loc>::v; }\n'),
'adl_value':(TAKES,T+'S<old::Loc> s;\n'+F+A+'int main() { return f2(s); }\n'),
'member_value':(TAKES,T+F+'int main() { return S<int>::g(old::Loc()); }\n'),
'expl_size':(TAKES,T+F+'template struct S<old::Loc>;\nint main() { return f1() - 1; }\n'),
'fails_in_both':(OTHER,T+'S<old::Loc> s;\n'+F+A+'template struct S<old::Loc>;\nint main() { return f2(s); }\n')}
P|={n+'_unmarked':(probe,m.replace(T,T+U)) for n,(probe,m) in list(P.items())}
P|={n:(probe,T+U+m) for n,probe,m in (
('only_member_expl',TAKES,'template struct S<old::Loc>;\nint main() { return S<old::Loc>::v; }\n'),
('only_member_adl',TAKES,A+'int main() { S<int> *p = nullptr; (void)p; extern S<old::Loc> s; return f2(s); }\nS<old::Loc> s;\n'),
('only_member_fails_in_both',OTHER,'template struct S<old::Loc>;\nint main() { return 0; }\n'),
('only_member_fails_in_both_adl',OTHER,A+'int main() { return 0; }\n'))}
for n,(probe,m) in P.items():
    for image,loc in(('s',LOC),('h',LOC.replace('namespace old','namespace neu')+'namespace old = neu;\n')):
        r=f'{W}/{n}/{image}'; os.makedirs(r+'/dep')
        for f,t in(('dep/dep.h',dep(probe)),('loc.h',loc),('m.cpp',m)): open(f'{r}/{f}','w').write(t)
        out=subprocess.run([K,'-std=c++23','-fsyntax-only','-fkiln-written-ref-keys','-fkiln-dump-written-refs','m.cpp'],cwd=r,capture_output=True,text=True)
        print('==',n,{'s':'as it is','h':'moved by hand'}[image],'exit',out.returncode)
        for l in (out.stdout+out.stderr).split('\n'):
            if l.startswith('keys') and 'partial:' in l: print('  ',l[:420])
