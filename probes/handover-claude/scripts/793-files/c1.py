S={}
CAST='template <class To, class From> bool isa(const From &f) { return f.kind == To::K; }\n'
def one(n,body,using='using acme::isa;\n',call='legacy::go(t)',dep=CAST,pre=''):
    S[n]={'dep/d.h':'#pragma once\nnamespace acme {\n'+dep+'}\n','own/a.h':'#pragma once\n#include "dep/d.h"\nnamespace legacy {\n'+pre+using+'struct Token { int kind; static constexpr int K = 3; };\n'+body+'}\n','own/a.cpp':'#include "own/a.h"\nint main() { legacy::Token t{3}; return '+call+'; }\n'}
SZ='inline int size(const Token &t) { return t.kind; }\n'
ZIP='template <class T> int zip(const T &t) { return t.kind + 1; }\n'
PL='inline int plain(int a) { return a + 1; }\n'
one('t_isa','template <class T> int go(const T &v) { return legacy::isa<Token>(v) + 1; }\n')
one('t_isa_unq','template <class T> int go(const T &v) { return isa<Token>(v) + 1; }\n')
one('f_isa','inline int go(const Token &v) { return legacy::isa<Token>(v) + 1; }\n')
one('f_isa_unq','inline int go(const Token &v) { return isa<Token>(v) + 1; }\n')
one('t_zip',ZIP+'template <class T> int go(const T &v) { return legacy::zip(v); }\n')
one('t_zip_none',ZIP+'template <class T> int go(const T &v) { return legacy::zip(v); }\n',using='')
one('f_zip',ZIP+'inline int go(const Token &v) { return legacy::zip(v); }\n')
one('t_plain','template <class T> int go(const T &v) { return legacy::plain(v.kind); }\n',using='using acme::plain;\n',dep=PL)
one('f_plain','inline int go(const Token &v) { return legacy::plain(v.kind); }\n',using='using acme::plain;\n',dep=PL)
one('t_type','template <class T> int go(const T &v) { legacy::Base b{v.kind}; return b.b; }\n',using='using acme::Base;\n',dep='struct Base { int b; };\n')
one('t_expl',ZIP+'template <class T> int go(const T &v) { return legacy::zip<T>(v); }\n')
