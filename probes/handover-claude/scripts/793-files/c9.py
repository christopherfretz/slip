exec(open('$BUILD/793-scratch/c7.py').read())
S={}
B3='template <class To, class From> requires (sizeof(From) > 1) bool isa(const From &f) { return false; }\n'
UN='template <class T> int go(const T &v) { return acme::isa<Token>(v) + 1; }\n'
VIA='template <class T> int go(const T &v) { return legacy::isa<Token>(v) + 1; }\n'
def tw(n,dep,use,go,more=''):
    for via,body in (('un',UN),('via',VIA)) if go is None else ((go,None),):
        S[n+'_'+via]={'dep/d.h':h(dep,ns('acme',OPTD)),'own/ll.h':'#pragma once\n#include "dep/d.h"\n'+ns('legacy',use),
         'own/a.h':'#pragma once\n#include "own/ll.h"\n'+more+ns('legacy',TOK+(body or go)),
         'own/a.cpp':'#include "own/a.h"\nint two();\nint main() { legacy::Token t{3}; return legacy::go(t) + two(); }\n',
         'own/c.cpp':'#include "own/a.h"\nnamespace legacy { struct Opt { int x; }; }\nint two() { legacy::Opt o{5}; return o.x; }\n'}
        w=dict(S[n+'_'+via]); w['own/c.cpp']='int two() { return 5; }\n'; S[n+'_'+via+'_w']=w
U='using acme::isa;\n'
tw('o_later',ns('acme',CAST),U,None,ns('acme','inline bool isa(int) { return true; }\n'))   # overload not named
tw('o_later_tmpl',ns('acme',CAST),U,None,ns('acme','template <class To> bool isa(const To *) { return false; }\n'))
tw('o_hidden',ns('acme','struct HF { int k; friend int isa(HF h) { return h.k; } };\n'+CAST),U,None)
tw('o_inline',ns('acme','inline namespace v1 {\n'+CAST+'}\n'),U,None)       # lands in acme, target in acme::v1
tw('o_inline_named',ns('acme','inline namespace v1 {\n'+CAST+'}\n'),'using acme::v1::isa;\n',None)
tw('o_inline_same',ns('acme','inline namespace v1 {\n'+CAST+'}\n'),'inline namespace v1 {\nusing acme::v1::isa;\n}\n',None) # lands in acme::v1
tw('o_sub',ns('acme','namespace d {\n'+CAST+'}\n'),'using acme::d::isa;\n',None)   # sub namespace, acme has none
