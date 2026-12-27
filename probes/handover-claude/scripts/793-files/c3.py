exec(open('$BUILD/793-scratch/c2.py').read())
for k in list(S):
    if not k.startswith(('p_','w_late_p')): del S[k]
OT='#include "own/a.h"\nnamespace legacy { struct Opt { int x; }; }\nint two() { legacy::Opt o{5}; legacy::Token t{4}; return o.x + legacy::go(t); }\n'
B2='struct Base { int b; static int v() { return 1; } };\n'; B3=B2.replace('return 1','return 20')
GB='template <class T> int zip(const T &t) { return t.kind + 1; }\ntemplate <class T> int go(const T &v) { return legacy::zip(v) + Base::v(); }\n'
# the right one, and its twin: the name in the destination is another class
one('p_dep',h(ns('acme','struct Opt { int d; };\n'+B2)),ns('legacy','using acme::Base;\n'+TOK+GB),MAIN2,own_c_cpp=OT)
one('x_dep',h(ns('other',B2),ns('acme','struct Opt { int d; };\n'+B3)),ns('legacy','using other::Base;\n'+TOK+GB),MAIN2,own_c_cpp=OT)
one('x_fn',h(ns('other',CAST),ns('acme','struct Opt { int d; };\n'+CAST.replace('f.kind == To::K','false'))),ns('legacy','using other::isa;\n'+TOK+GO),MAIN2,own_c_cpp=OT)
one('x_fnzip',h(ns('other',CAST),ns('acme','struct Opt { int d; };\n'+CAST.replace('f.kind == To::K','false'))),ns('legacy','using other::isa;\n'+TOK+ZIP),MAIN2,own_c_cpp=OT)
