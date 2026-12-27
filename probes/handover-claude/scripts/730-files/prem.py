import runpy
P0 = runpy.run_path('$BUILD/changed-scratch/att/programs.py')['P']
OWN = P0['ok_own_loses_dep']['own.h']
OS = P0['ok_own_loses_dep']['dep/os.h']
USER = '#include "own.h"\nint g();\nnamespace legacy {\nint run() { os o; return P::put(o); }\n}\nint main() { return legacy::run() + g(); }\n'
P = {}
P['curable'] = {'dep/os.h': OS, 'own.h': OWN, 'a.cpp': USER,
  'b.cpp': 'namespace legacy { int k(){return 7;} }\nnamespace other { namespace acme { int k(); } }\nusing namespace other;\nint g(){return legacy::k();}\n'}
P['incurable'] = {'dep/os.h': OS, 'own.h': OWN, 'a.cpp': USER,
  'dep/tn.h': P0['mixed']['dep/tn.h'], 'b.h': P0['mixed']['own.h'],
  'b.cpp': '#include "b.h"\nnamespace legacy {\nint name() { return P::name(); }\n}\nint g() { return legacy::name(); }\n'}
P['incurable']['b.h'] = P['incurable']['b.h'].replace('struct P ', 'struct B ').replace('Info<P>', 'Info<B>')
P['incurable']['b.cpp'] = P['incurable']['b.cpp'].replace('P::', 'B::')
P['wrong_beside'] = {**{k: v for k, v in P['incurable'].items() if k not in ('own.h', 'dep/os.h')}, 'dep/op.h': P0['bad_own']['dep/op.h'], 'own.h': P0['bad_own']['own.h'],
  'a.cpp': '#include "own.h"\nint g();\nnamespace legacy {\nint run() { return use(other::W()); }\n}\nint main() { return legacy::run() + g(); }\n'}
LATE = {'c.cpp': '#include "late.h"\nnamespace legacy { int late() { return 1; } }\n', 'late.h': '#pragma once\n', 'late': ['late.h']}
P['unread_plain'] = {'h.h': '#pragma once\nnamespace legacy { inline int f() { return 7; } }\n', 'a.cpp': '#include "h.h"\nint main() { return legacy::f(); }\n', **LATE}
P['unread_adl'] = {'dep/t.h': '#pragma once\nnamespace g { template <class T> int call(T t) { return f(t); } }\n', 'h.h': '#pragma once\n#include "dep/t.h"\nnamespace legacy { struct A {}; inline int f(A) { return 7; } }\n', 'a.cpp': '#include "h.h"\nint main() { return g::call(legacy::A()); }\n', **LATE}
P['unread_premise'] = {'dep/os.h': OS, 'own.h': OWN, 'a.cpp': P0['ok_own_loses_dep']['a.cpp'], **LATE}
for p in P.values():
    p['after'] = None; p['opts'] = []; p['cc'] = ['clang++-19', 'g++-13']
Q = {}
MAINFILE = OWN.replace('#pragma once\n', '')
Q['main_file'] = {'dep/os.h': OS, 'a.cpp': MAINFILE + 'namespace legacy {\nint run() { os o; return P::put(o); }\n}\nint main() { return legacy::run(); }\n'}
Q['main_file_stay'] = {'a.cpp': 'namespace legacy {\nstruct os { int n = 0; };\ninline os &operator<<(os &o, int v) { o.n += v; return o; }\ntemplate <class T> int put(os &o, T t) { o << t; return o.n; }\nstruct V { int v = 7; };\ninline os &operator<<(os &o, V v) { o.n += v.v; return o; }\nint run() { os o; return put(o, 7); }\n}\nint main() { return legacy::run(); }\n', 'dep/x.h': '\n'}
for p in Q.values():
    p['after'] = None; p['opts'] = []; p['cc'] = ['clang++-19', 'g++-13']
P.update(Q)
R = {
 'api.h': "#pragma once\nnamespace legacy {\nnamespace remarks {\ninline int moved_remark() { return 4; }\n}\n}\n",
 'dep/use.h': "#pragma once\ninline int use_it() { return remarks::moved_remark(); }\n",
 'b.cpp': '#include "api.h"\nusing namespace legacy;\n#include "dep/use.h"\nint g() { return use_it() + 3; }\n', 'dep/os.h': OS}
Q = {}
Q['frozen_main_file'] = {**R, 'a.cpp': MAINFILE + 'int g();\nnamespace legacy {\nint run() { os o; return P::put(o); }\n}\nint main() { return legacy::run() + g(); }\n'}
Q['frozen_premise'] = {**R, 'own.h': OWN, 'a.cpp': USER}
Q['broken_main_file'] = {**{k: v for k, v in P['incurable'].items() if k not in ('own.h', 'a.cpp')}, 'a.cpp': Q['frozen_main_file']['a.cpp']}
for p in Q.values():
    p['after'] = None; p['opts'] = []; p['cc'] = ['clang++-19', 'g++-13']
P.update(Q)
S = {'dep/os.h': OS.replace('namespace legacy {', 'namespace legacy { namespace sys {').rstrip()+'}\n',
 'own.h': OWN.replace('namespace legacy {', 'namespace legacy { namespace sys {').rstrip()+'}\n',
 'a.cpp': '#include "own.h"\nint g();\nnamespace legacy { namespace sys {\nint run() { os o; return P::put(o); }\n} }\nint main() { return legacy::sys::run() + g(); }\n',
 'b.cpp': 'namespace legacy { namespace sys { int f() { return 7; } } }\nusing namespace legacy;\nnamespace app {\nnamespace msys { int f(); }\nnamespace legacy { int other(); }\nint q() { return sys::f(); }\n}\nint g() { return app::q(); }\n',
 'after': None, 'opts': ['--from', 'legacy::sys', '--to', 'legacy::msys'], 'cc': ['clang++-19', 'g++-13']}
P['later'] = S
W = {
 'dep/ro.h': "#pragma once\nnamespace legacy {\ntemplate <class T> struct Expected { T value; };\nnamespace remarks {\nstruct P { int v; };\nExpected<P> make();\n}\n}\n",
 'dep/use.h': "#pragma once\ninline int use_it() { return remarks::moved_remark(); }\n",
 'api.h': R['api.h'], 'dep/os.h': OS, 'own.h': OWN,
 'a.cpp': '#include "own.h"\nnamespace legacy { int run() { os o; return P::put(o); } }\n',
 'main.cpp': '#include "dep/ro.h"\n#include "api.h"\nusing namespace legacy;\nusing namespace legacy::remarks;\n#include "dep/use.h"\nExpected<P> remarks::make() { return Expected<P>{P{3}}; }\nint main() { return (::legacy::remarks::make().value.v == 3 && use_it() == 4) ? 0 : 1; }\n'}
P['frozen'] = {**W, 'after': None, 'opts': [], 'cc': ['clang++-19', 'g++-13']}
