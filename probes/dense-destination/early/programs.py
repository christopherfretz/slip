"""The class "instantiated early, hook later". A template in owned code calls an unqualified hook with a moved type. It is used before
the read-only destination header, which has an unconstrained hook of that name, is read. After the move (legacy -> acme) the hook is
visible at the end of the unit, not at the use. P[name] = dict(files, std = the lowest standard). Values are exit codes: 1 = own hook, 7 = the destination's."""
P={}
T='struct B { int v = 1; };\nstruct R : B {};\n'
def add(name,hook,own,tmpl,call,pre='',std=17,types=T):
    P[name]=dict(std=std,files={
        'dep/d.h':'#pragma once\nnamespace acme {\n'+hook+'\n}\n',
        'own.h':'#pragma once\n'+pre+'namespace legacy {\n'+types+own+'\n}\n'+tmpl+'\nnamespace legacy {\ninline int f() { '+call+' }\n}\n',
        'm.cpp':'#include "own.h"\n#include "dep/d.h"\nint main() { return legacy::f(); }\n'})
H='template <class T> constexpr int pick(const T &) { return 7; }'; O='constexpr int pick(const B &) { return 1; }'
for n,t,c,s in (
 ('function template','template <class T> int use(T a) { return pick(a); }','return use(R());',17),
 ('constexpr function template','template <class T> constexpr int use(T a) { return pick(a); }','return use(R());',17),
 ('constexpr function template, constant','template <class T> constexpr int use(T a) { return pick(a); }','constexpr int n = use(R()); return n;',17),
 ('consteval function template','template <class T> consteval int use(T a) { return pick(a); }','return use(R());',20),
 ('function template, deduced return type','template <class T> auto use(T a) { return pick(a); }','return use(R());',17),
 ('generic lambda','','auto use = [](auto a) { return pick(a); }; return use(R());',17),
 ('generic lambda, return type written','','auto use = [](auto a) -> int { return pick(a); }; return use(R());',17),
 ('variable template','template <class T> int n = pick(T());','return n<R>;',17),
 ('variable template, const','template <class T> const int n = pick(T());','return n<R>;',17),
 ('variable template, constexpr','template <class T> constexpr int n = pick(T());','return n<R>;',17),
 ('default argument','template <class T> int use(T a, int n = pick(T())) { return n; }','return use(R());',17),
 ('default argument, constexpr','template <class T> constexpr int use(T a, int n = pick(T())) { return n; }','return use(R());',17),
 ('default template argument','template <class T, int n = pick(T())> int use(T a) { return n; }','return use(R());',17),
 ('member of a class template','template <class T> struct X { int m() { return pick(T()); } };','return X<R>().m();',17),
 ('member of a class template, constexpr','template <class T> struct X { constexpr int m() const { return pick(T()); } };','return X<R>().m();',17),
 ('constructor of a class template, constexpr','template <class T> struct X { int n; constexpr X() : n(pick(T())) {} };','return X<R>().n;',17),
 ('default member initializer','template <class T> struct X { int n = pick(T()); };','return X<R>().n;',17),
 ('static data member, inline','template <class T> struct X { static inline int n = pick(T()); };','return X<R>::n;',17),
 ('static data member, constexpr','template <class T> struct X { static constexpr int n = pick(T()); };','return X<R>::n;',17),
 ('enumerator in a class template','template <class T> struct X { enum { n = pick(T()) }; };','return X<R>::n;',17),
 ('if constexpr in a template','template <class T> int use(T a) { if constexpr (pick(T()) == 1) return 1; else return 7; }','return use(R());',17),
 ('requires clause','template <class T> int use(T) { return 7; }\ntemplate <class T> requires (pick(T()) == 1) int use(T) { return 1; }','return use(R());',20)):
    add(n,H,O,t,c,std=s)
add('noexcept','template <class T> constexpr int pick(const T &) noexcept(false) { return 7; }','constexpr int pick(const B &) noexcept { return 1; }','template <class T> void use(T a) noexcept(noexcept(pick(a))) {}','return noexcept(use(R())) ? 1 : 7;')
add('range-for in a constexpr template','inline constexpr int x[1] = {7};\ntemplate <class T> constexpr const int *begin(const T &) { return x; }\ntemplate <class T> constexpr const int *end(const T &) { return x + 1; }',
    'inline constexpr int y[1] = {1};\nconstexpr const int *begin(const B &) { return y; }\nconstexpr const int *end(const B &) { return y + 1; }','template <class T> constexpr int use(T r) { int s = 0; for (int i : r) s += i; return s; }','return use(R());')
add('operator == in a constexpr template','template <class T> constexpr bool operator==(const T &, const T &) { return false; }','constexpr bool operator==(const B &, const B &) { return true; }','template <class T> constexpr int use(T a) { return a == a ? 1 : 7; }','return use(R());')
S='template <class T> constexpr void swap(T &a, T &) { a.v = 7; }'; Q='struct R { int v = 1; };\n'
add('swap, own hook for a base',S,'constexpr void swap(B &, B &) {}','template <class T> constexpr int use(T a) { T b = a; swap(a, b); return a.v; }','return use(R());')
add('swap, using std::swap',S,'','template <class T> constexpr int use(T a) { T b = a; using std::swap; swap(a, b); return a.v; }','return use(R());',pre='#include <utility>\n',types=Q)
add('swap, std::reverse',S,'','','R a[2]; std::reverse(a, a + 2); return a[0].v;',pre='#include <algorithm>\n',types=Q)
add('swap, std::sort',S,'constexpr bool operator<(const R &a, const R &b) { return a.v < b.v; }','','R a[40]; std::sort(a, a + 40); return a[0].v;',pre='#include <algorithm>\n',types=Q)
