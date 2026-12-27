exec(open('$BUILD/793-scratch/c2.py').read())
S={}
F='inline int f(int a) { return a + 1; }\n'
OPTD='struct Opt { int d; };\n'
def prog(n,legacy_more,dep_after='',own_after='',stay=False,main='return legacy::go(t)'):
    base=CAST+F+(OPTD if stay else '')
    S[n]={'dep/d.h':h(ns('acme',base)),
      'dep/late.h':h(ns('acme','struct Q { int kind; static constexpr int K = 3; };\n'+dep_after)),
      'own/ll.h':'#pragma once\n#include "dep/d.h"\n'+ns('legacy','using acme::isa;\nusing acme::f;\n'),
      'own/a.h':'#pragma once\n#include "own/ll.h"\n#include "dep/late.h"\n'+ns('legacy',TOK+legacy_more)+own_after,
      'own/a.cpp':'#include "own/a.h"\nint main() { legacy::Token t{3}; %s; }\n'%main}
    if stay:
        S[n]['own/c.cpp']='#include "own/a.h"\nnamespace legacy { struct Opt { int x; }; }\nint two() { legacy::Opt o{5}; return o.x; }\n'
        S[n]['own/a.cpp']='#include "own/a.h"\nint two();\nint main() { legacy::Token t{3}; %s + two(); }\n'%main
OW_D='template <class T> int go(const T &v) { return acme::isa<Token>(v) + 1; }\n'
OW_N='template <class T> int go(const T &v) { return v.kind + acme::f(1); }\n'
OW_C='template <class T> int go(const T &v) { return acme::f(v.kind); }\n'
OW_P='inline int go(const Token &v) { return v.kind + acme::f(1); }\n'
PL='template <class T> int go(const T &v) { return v.kind; }\n'
for st in ('','_p'):
    s=bool(st)
    prog('n_dep_tid'+st,OW_D,stay=s)        # unedited, dependent template-id, owned
    prog('n_nondep'+st,OW_N,stay=s)         # unedited, non-dependent, in a template
    prog('n_depcall'+st,OW_C,stay=s)        # unedited, dependent argument
    prog('n_plain'+st,OW_P,stay=s)          # unedited, plain function
    prog('n_ro'+st,PL,'template <class T> int use(const T &q) { return acme::isa<Q>(q) + isa<Q>(q) + acme::f(q.kind) + f(q.kind); }\ninline int use2() { return acme::f(1) + f(2); }\n',stay=s,main='acme::Q q{3}; return legacy::go(t) + acme::use(q) + acme::use2()') # read-only text after it
    prog('n_ownacme'+st,PL,'',ns('acme','template <class T> int use(const T &q) { return acme::isa<Q>(q) + isa<Q>(q) + f(q.kind); }\ninline int use2() { return acme::f(1) + f(2); }\n'),stay=s,main='acme::Q q{3}; return legacy::go(t) + acme::use(q) + acme::use2()') # owned text in acme
