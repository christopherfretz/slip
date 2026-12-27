S={}
CAST='template <class To, class From> bool isa(const From &f) { return f.kind == To::K; }\n'
TOK='struct Token { int kind; static constexpr int K = 3; };\n'
GO='template <class T> int go(const T &v) { return legacy::isa<Token>(v) + 1; }\n'
def h(*parts): return '#pragma once\n'+''.join(parts)
def ns(n,b): return 'namespace '+n+' {\n'+b+'}\n'
MAIN='#include "own/a.h"\nint main() { legacy::Token t{3}; return legacy::go(t); }\n'
MAIN2='#include "own/a.h"\nint two();\nint main() { legacy::Token t{3}; return legacy::go(t) + two(); }\n'
OPT='#include "own/a.h"\nnamespace legacy { struct Opt { int x; }; }\nint two() { legacy::Opt o{5}; legacy::Token t{4}; return o.x + legacy::go(t); }\n'
def one(n,dep,own,main=MAIN,**more):
    S[n]={'dep/d.h':dep,'own/a.h':'#pragma once\n#include "dep/d.h"\n'+own,'own/a.cpp':main,**{k.replace('_','/',1).replace('_','.'):v for k,v in more.items()}}
D=h(ns('acme',CAST)); U='using acme::isa;\n'
# whole namespace
one('r_isa',D,ns('legacy',U+TOK+GO))
one('r_unq',D,ns('legacy',U+TOK+GO.replace('legacy::isa','isa')))
one('r_set',h(ns('acme',CAST+'template <class To, class From> bool isa(const From *f) { return f->kind == To::K; }\n')),ns('legacy',U+TOK+'template <class T> int go(const T &v) { return legacy::isa<Token>(v) + legacy::isa<Token>(&v); }\n'))
one('r_nested',D,ns('legacy',TOK+ns('sub',U)+GO.replace('legacy::isa','legacy::sub::isa')))
one('r_third',h(ns('other',CAST)),ns('legacy','using other::isa;\n'+TOK+GO))
one('r_thirdset',h(ns('other',CAST),ns('acme','template <class To> bool isa(int f) { return f == To::K; }\n')),ns('legacy','using other::isa;\n'+TOK+GO))
one('r_nontmpl',h(ns('acme','inline int zap(int a) { return a + 1; }\ninline int zap(long a) { return 7; }\n')),ns('legacy','using acme::zap;\n'+TOK+'template <class T> int go(const T &v) { return legacy::zap(v.kind); }\n'))
# partial: Opt stays
P=h(ns('acme',CAST+'struct Opt { int d; };\n'))
one('p_isa',P,ns('legacy',U+TOK+GO),MAIN2,own_c_cpp=OPT)
ZIP='template <class T> int zip(const T &t) { return t.kind + 1; }\ntemplate <class T> int go(const T &v) { return legacy::zip(v); }\n'
one('p_zip',P,ns('legacy',U+TOK+ZIP),MAIN2,own_c_cpp=OPT)
one('p_zip0',P,ns('legacy',TOK+ZIP),MAIN2,own_c_cpp=OPT)
one('p_type',h(ns('acme',CAST+'struct Opt { int d; };\nstruct Base { int b; };\n')),ns('legacy','using acme::Base;\n'+TOK+ZIP),MAIN2,own_c_cpp=OPT)
one('p_third',h(ns('other',CAST),ns('acme','struct Opt { int d; };\n')),ns('legacy','using other::isa;\n'+TOK+GO),MAIN2,own_c_cpp=OPT)
one('p_nested',P,ns('legacy',TOK+ns('sub',U)+GO.replace('legacy::isa','legacy::sub::isa')),MAIN2,own_c_cpp=OPT)
# wrong twins: the destination's set is larger or another
LATE='template <class To, class From> requires (sizeof(From) > 1) bool isa(const From &f) { return false; }\n'
one('w_late',D,ns('legacy',U+TOK)+ns('acme',LATE)+ns('legacy',GO))
one('w_late_p',P,ns('legacy',U+TOK)+ns('acme',LATE)+ns('legacy',GO),MAIN2,own_c_cpp=OPT)
NT='inline int zap(long a) { return 7; }\n'
one('w_nt',h(ns('acme',NT)),ns('legacy','using acme::zap;\n'+TOK)+ns('acme','inline int zap(int a) { return a + 1; }\n')+ns('legacy','template <class T> int go(const T &v) { return legacy::zap(v.kind); }\n'))
one('w_other',h(ns('other',CAST),ns('acme',LATE)),ns('legacy','using other::isa;\n'+TOK+GO))
one('w_same',h(ns('other',CAST),ns('acme',CAST.replace('f.kind == To::K','false'))),ns('legacy','using other::isa;\n'+TOK+GO))
