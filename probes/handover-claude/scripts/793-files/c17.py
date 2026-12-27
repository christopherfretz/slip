S={}
CAST='template <class To, class From> bool isa(const From &f) { return f.kind == To::K; }\n'
def two(n,use,using=True,dep2='struct Opt { int o; };\n',own='struct Opt { int o; };\n',b='',call=True):
    S[n]={'dep/d.h':'#pragma once\nnamespace acme {\n'+CAST+'}\n','dep/e.h':'#pragma once\nnamespace acme { '+dep2+'}\n',
     'own/a.h':'#pragma once\n#include "dep/d.h"\nnamespace legacy {\n'+('using acme::isa;\n' if using else '')+own+'struct Token { int kind; static constexpr int K = 3; };\ninline int size(const Token &t) { return t.kind; }\n'+('template <class T> int zip(const T &t) { return size(t) + 1; }\n' if call else '')+'template <class T> int go(const T &v) { return '+use+' + 1; }\n}\n',
     'own/a.cpp':'#include "own/a.h"\nint other();\nint main() { legacy::Token t{3}; legacy::Opt o{1}; return legacy::go(t) + '+('legacy::zip(t)' if call else '0')+' + o.o + other(); }\n',
     'own/b.cpp':'#include "own/a.h"\n#include "dep/e.h"\n'+b+'int other() { return legacy::go(legacy::Token{3}) + acme::Opt{2}.o; }\n'}

def one(n,body,using='using acme::isa;\n',call='legacy::go(t)'):
    S[n]={'dep/d.h':'#pragma once\nnamespace acme {\n'+CAST+'}\n','own/a.h':'#pragma once\n#include "dep/d.h"\nnamespace legacy {\n'+using+'struct Token { int kind; static constexpr int K = 3; };\ninline int size(const Token &t) { return t.kind; }\ntemplate <class T> int zip(const T &t) { return size(t) + 1; }\n'+body+'}\n','own/a.cpp':'#include "own/a.h"\nusing namespace legacy;\nint main() { legacy::Token t{3}; return '+call+'; }\n'}
one('ref','template <class T> int go(const T &v) { return legacy::zip(v) + legacy::isa<Token>(v); }\n')
one('expl','template <class T> int go(const T &v) { return legacy::zip<T>(v) + isa<Token>(v); }\n')
one('expl_unused','template <class T> int go(const T &v) { return legacy::zip<T>(v); }\n')
one('expl_none','template <class T> int go(const T &v) { return legacy::zip<T>(v); }\n',using='')
one('expl_mix','template <class T> int go(const T &v) { return legacy::zip(v) + legacy::zip<T>(v); }\n')
one('expl_mix_none','template <class T> int go(const T &v) { return legacy::zip(v) + legacy::zip<T>(v); }\n',using='')
one('expl_none_isa','template <class T> int go(const T &v) { return legacy::zip<T>(v) + acme::isa<Token>(v); }\n',using='')
one('type','template <class T> int go(const T &v) { return legacy::zip(v) + legacy::zip<T>(v); }\n',using='using acme::Base;\n')
S['type']['dep/d.h']=S['type']['dep/d.h'].replace('namespace acme {\n','namespace acme {\nstruct Base { int b; };\n')
