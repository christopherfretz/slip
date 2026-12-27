S={}
CAST='template <class To, class From> bool isa(const From &f) { return f.kind == To::K; }\n'
def two(n,use,using=True,dep2='struct Opt { int o; };\n',own='struct Opt { int o; };\n',b='',call=True):
    S[n]={'dep/d.h':'#pragma once\nnamespace acme {\n'+CAST+'}\n','dep/e.h':'#pragma once\nnamespace acme { '+dep2+'}\n',
     'own/a.h':'#pragma once\n#include "dep/d.h"\nnamespace legacy {\n'+('using acme::isa;\n' if using else '')+own+'struct Token { int kind; static constexpr int K = 3; };\ninline int size(const Token &t) { return t.kind; }\n'+('template <class T> int zip(const T &t) { return size(t) + 1; }\n' if call else '')+'template <class T> int go(const T &v) { return '+use+' + 1; }\n}\n',
     'own/a.cpp':'#include "own/a.h"\nint other();\nint main() { legacy::Token t{3}; legacy::Opt o{1}; return legacy::go(t) + '+('legacy::zip(t)' if call else '0')+' + o.o + other(); }\n',
     'own/b.cpp':'#include "own/a.h"\n#include "dep/e.h"\n'+b+'int other() { return legacy::go(legacy::Token{3}) + acme::Opt{2}.o; }\n'}

Z=' + legacy::zip(v)'
two('q_plain','isa<Token>(v)'+Z)
two('q_acme','acme::isa<Token>(v)'+Z)
two('q_unused','0'+Z)
two('q_no_using','acme::isa<Token>(v)'+Z,using=False)
two('q_size','isa<Token>(v) + legacy::size(v)')
two('q_leg','legacy::isa<Token>(v)')
two('q_leg_nousing_fn','legacy::zip<T>(v)')
