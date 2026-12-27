exec(open('$BUILD/793-scratch/c7.py').read())
S={}
B3='template <class To, class From> requires (sizeof(From) > 1) bool isa(const From &f) { return false; }\n'
def tw(n,use,go,dep_more='',stay=True):
    S[n]={'dep/d.h':h(ns('third',B3),ns('acme',CAST+OPTD)),'own/ll.h':'#pragma once\n#include "dep/d.h"\n'+ns('legacy',use),
      'own/a.h':'#pragma once\n#include "own/ll.h"\n'+dep_more+ns('legacy',TOK+go),
      'own/a.cpp':'#include "own/a.h"\nint two();\nint main() { legacy::Token t{3}; return legacy::go(t) + two(); }\n',
      'own/c.cpp':'#include "own/a.h"\nnamespace legacy { struct Opt { int x; }; }\nint two() { legacy::Opt o{5}; return o.x; }\n'}
UN='template <class T> int go(const T &v) { return acme::isa<Token>(v) + 1; }\n'
VIA='template <class T> int go(const T &v) { return legacy::isa<Token>(v) + 1; }\n'
tw('t_third_unedited','using third::isa;\n',UN)      # moving it changes the unedited call: true -> false
tw('t_third_via','using third::isa;\n',VIA)           # control: third namespace, set grows by acme's own
tw('t_late_unedited','using acme::isa;\n',UN,ns('acme','struct Q {};\n'))       # right
tw('t_late_via','using acme::isa;\n',VIA,ns('acme',B3))  # acme gains a better one before the call: true -> false
