S={}
def Q(n,dep,own,cpp): S[n]={'dep/d.h':dep,'own/a.h':own,'own/a.cpp':cpp}
CAST='''template <class To, class From> bool isa(const From &f) { return f.kind == To::K; }
struct Base { int kind; };
'''
def mk(n,using,body,call,stay=True,dep2=''):
    dep='#pragma once\nnamespace acme {\n'+CAST+('struct Dense { int d; };\ninline int stayer() { return 2; }\n' if stay else '')+dep2+'}\n'
    own='#pragma once\n#include "dep/d.h"\nnamespace legacy {\n'+using+('inline int stayer() { return 1; }\n' if stay else '')+'''struct Token { int kind; static constexpr int K = 3; };
inline int size(const Token &t) { return t.kind; }
template <class T> int zip(const T &t) { return size(t) + 1; }
'''+body+'}\n'
    cpp='#include "own/a.h"\nusing namespace legacy;\nint main() { legacy::Token t{3}; return '+call+'; }\n'
    Q(n,dep,own,cpp)
U='using acme::isa;\n'
B1='template <class T> struct Box { T v; int go() const { return legacy::size(v) + legacy::zip(v); } bool is() const { return isa<Token>(v); } };\n'
C1='legacy::Box<legacy::Token>{t}.go() + legacy::Box<legacy::Token>{t}.is()'
B2='template <class T> int go(const T &v) { return legacy::zip(v) + legacy::isa<Token>(v); }\n'
for st in(True,False):
    k='stays_' if st else 'moves_'
    mk(k+'isa_box',U,B1,C1,st)
    mk(k+'isa_fn',U,B2,'legacy::go(t)',st)
    mk(k+'no_using','',B1.replace('isa<','acme::isa<'),C1,st)
    mk(k+'class','using acme::Base;\n',B1.replace('isa<','acme::isa<')+'inline int kk(const Base &b) { return b.kind; }\n',C1+' + kk(legacy::Base{1})',st)
    mk(k+'fn','using acme::plain;\n',B1.replace('isa<','acme::isa<'),C1+' + legacy::plain(t.kind)',st,dep2='inline int plain(int a) { return a; }\n')
