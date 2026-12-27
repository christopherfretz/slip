# B: the chosen function changes and no name is written. acme part read-only, legacy part owned.
P={}
def add(n,d,o,m='int main() { return legacy::f(); }\n',**k):
    for t,i in(('','#include "dep/d.h"\n#include "own.h"\n'),(', read after','#include "own.h"\n#include "dep/d.h"\n')):
        P[n+t]=dict(files={'dep/d.h':'#pragma once\n'+d,'own.h':'#pragma once\n'+o,'m.cpp':k.get('pre','')+i+m},**{x:y for x,y in k.items() if x!='pre'})
A=lambda s:'namespace acme {\n'+s+'\n}\n'
L=lambda s,e='enum E { a = 1, b = 1 };':'namespace legacy {\n'+e+'\n'+s+'\n}\n'
# built-in on an enumeration -> user operator
for n,op,ex,r in(('==','==','a == b',2),('!=','!=','(a != b) + 1',6),('<','<','(a < b) + 1',6),('<<','<<','a << b',5),('+','+','a + b',5),('&&','&&','a && b',5),('comma',',','(a, b)',5)):
    add(f'o binary {n}',A(f'template <class E> int operator{op}(E, E) {{ return {r}; }}'),L(f'inline int f() {{ return {ex}; }}'))
for n,op,ex in(('-','-','-a + 2'),('!','!','!a + 1'),('~','~','~a + 5'),('+','+','+a')):
    add(f'o unary {n}',A(f'template <class E> int operator{op}(E) {{ return 7; }}'),L(f'inline int f() {{ return {ex}; }}'))
for op in('+=','|=','<<='):
    add(f'o compound {op}',A(f'template <class E> int operator{op}(int &x, E) {{ return x = 7; }}'),L(f'inline int f() {{ int x = 1; x {op} a; return x; }}'))
add('o != through a rewritten ==',A('template <class E> bool operator==(E, E) { return false; }'),L('inline int f() { return (a != b) + 1; }'),min=20)
add('o < through <=>',A('struct O { int v; friend bool operator<(O o, int) { return true; } };\ntemplate <class E> O operator<=>(E, E) { return O{1}; }'),L('inline int f() { return (a < b) + 1; }'),min=20)
S='struct S { int v = 1; operator int() const { return v; } };'
add('v conversion, binary +',A('template <class T> int operator+(const T &, int) { return 7; }'),L('inline int f() { return S() + 1; }',S))
add('v conversion, ==',A('template <class T> int operator==(const T &, int) { return 7; }'),L('inline int f() { return S() == 1; }',S))
add('v conversion, unary',A('template <class T> int operator-(const T &) { return 7; }'),L('inline int f() { return -S() + 3; }',S))
add('v conversion, call',A('template <class T> int h(const T &) { return 7; }'),L('inline int h(int) { return 1; }\ninline int f() { return h(S()); }',S))
add('v conversion, call of a global function',A('template <class T> int h(const T &) { return 7; }'),'inline int h(int) { return 1; }\n'+L('inline int f() { return h(S()); }',S))
add('u other user operator',A('template <class T> int operator+(const T &, const T &) { return 7; }'),L('inline int operator+(const B &, const B &) { return 1; }\ninline int f() { return R() + R(); }','struct B {};\nstruct R : B {};'))
add('u operator of the global namespace',A('template <class T> int operator+(const T &, const T &) { return 7; }'),'struct B {};\ninline int operator+(const B &, const B &) { return 1; }\n'+L('struct R : B {};','')+'inline int f() { return legacy::R() + legacy::R(); }\n','int main() { return f(); }\n')
# places
V='struct V { int v, w; operator int() const { return v; } };\ntemplate <class E> constexpr V operator|(E, E) { return V{7, 7}; }'
add('p sizeof',A(V),L('inline int f() { return sizeof(a | b); }'))
add('p decltype',A(V),L('inline int f() { return sizeof(decltype(a | b)); }'))
add('p array bound',A('template <class E> constexpr int operator|(E, E) { return 7; }'),L('inline int f() { char c[a | b]; return sizeof c; }'))
add('p template argument',A('template <class E> constexpr int operator|(E, E) { return 7; }'),L('template <int N> struct K { static constexpr int v = N; };\ninline int f() { return K<(a | b)>::v; }'))
add('p enumerator value',A('template <class E> constexpr int operator|(E, E) { return 7; }'),L('enum F { z = a | b };\ninline int f() { return z; }'))
add('p default argument',A(V),L('inline int g(int x = a | b) { return x; }\ninline int f() { return g(); }'))
add('p default member initializer',A(V),L('struct M { int x = a | b; };\ninline int f() { return M().x; }'))
add('p noexcept',A('template <class E> int operator|(E, E) { return 7; }'),L('inline int f() { return noexcept(a | b) + 1; }'))
add('p macro',A(V),L('#define BOTH(x, y) ((x) | (y))\ninline int f() { return BOTH(a, b); }'))
add('p lambda',A(V),L('inline int f() { return [](auto x) -> int { return x | b; }(a); }'))
add('p template',A(V),L('inline int f();')+'template <class T> int u(T x) { return x | x; }\ninline int legacy::f() { return u(a); }\n')
add('p moved template',A(V),L('template <class T> int u(T x) { return x | x; }\ninline int f() { return u(a); }'))
add('p template, value only',A('template <class E> constexpr int operator|(E, E) { return 7; }'),'template <class T> int u(T x) { return x | x; }\n'+L('inline int f() { return u(a); }'))
add('p requires',A('struct N {};\ntemplate <class E> N operator|(E, E) { return N(); }'),L('template <class T> int u(T x) { if constexpr (requires { int(x | x); }) return 1; else return 7; }\ninline int f() { return u(a); }'),min=20)
# no written use at all
add('n defaulted ==',A('template <class E> constexpr bool operator==(E, E) { return false; }'),L('struct S { E e; bool operator==(const S &) const = default; };\ninline int f() { return (S{a} == S{b}) + 1; }'),min=20)
add('n defaulted <=>',A('#include <compare>\n'.replace('#include <compare>\n','')+'template <class E> constexpr std::strong_ordering operator<=>(E, E) { return std::strong_ordering::less; }'),L('struct S { E e; auto operator<=>(const S &) const = default; };\ninline int f() { return (S{a} < S{b}) + 1; }'),min=20,pre='#include <compare>\n')
T='namespace std {\ntemplate <> struct tuple_size<legacy::S> { static constexpr int value = 1; };\ntemplate <> struct tuple_element<0, legacy::S> { using type = int; };\n}\n'
add('n structured binding, get',A('template <int I, class T> int get(const T &) { return 7; }\ntemplate <decltype(sizeof 0) I, class T> int get(const T &) { return 7; }'.split('\n')[1]),L('template <decltype(sizeof 0) I> int get(const B &) { return 1; }','struct B {};\nstruct S : B {};')+T+L('inline int f() { auto [x] = S(); return x; }',''),pre='#include <utility>\n')
CO='''struct W { int v; bool await_ready() const { return true; } void await_suspend(std::coroutine_handle<>) const {} int await_resume() const { return v; } };
struct X { struct promise_type { int v = 0; X get_return_object() { return X{std::coroutine_handle<promise_type>::from_promise(*this)}; } std::suspend_never initial_suspend() { return {}; } std::suspend_always final_suspend() noexcept { return {}; } void return_value(int x) { v = x; } void unhandled_exception() {} }; std::coroutine_handle<promise_type> h; };
'''
add('n co_await',A('template <class T, class = typename T::aw> W operator co_await(const T &) { return W{7}; }'),L('inline W operator co_await(const B &) { return W{1}; }\ninline X c() { co_return co_await S(); }\ninline int f() { X x = c(); return x.h.promise().v; }','struct B {};\nstruct S : B { using aw = int; };'),min=20,pre='#include <coroutine>\n'+CO)
# range-for
AR='inline int x[1] = {7};\ntemplate <class T> const int *begin(const T &) { return x; }\ntemplate <class T> const int *end(const T &) { return x + 1; }'
BE='inline int y[1] = {1};\ninline const int *begin(const B &) { return y; }\ninline const int *end(const B &) { return y + 1; }\n'
F='int s = 0; for (int i : r) s += i; return s;'
add('r base',A(AR),L(BE+'inline int f() { R r; '+F+' }','struct B {};\nstruct R : B {};'))
add('r base in another namespace',A(AR),'namespace third {\nstruct B {};\n'+BE+'}\n'+L('inline int f() { R r; '+F+' }','struct R : third::B {};'))
add('r class template',A(AR),L('inline int y[1] = {1};\ntemplate <class T> const int *begin(R<T> &) { return y; }\ntemplate <class T> const int *end(R<T> &) { return y + 1; }\ninline int f() { const R<int> r; '+F+' }','template <class T> struct R { R() {} };').replace('(R<T> &)','(B<T> &)').replace('template <class T> struct R { R() {} };','template <class T> struct B {};\ntemplate <class T> struct R : B<T> { R() {} };').replace('const R<int> r','R<int> r'))
add('r in a template',A(AR),L(BE,'struct B {};\nstruct R : B {};')+'template <class T> int u(T r) { '+F+' }\ninline int f() { return u(legacy::R()); }\n','int main() { return f(); }\n')
add('r in a moved template',A(AR),L(BE+'template <class T> int u(T r) { '+F+' }\ninline int f() { return u(R()); }','struct B {};\nstruct R : B {};'))
# a built-in comparison of two equal enumeration types is a candidate of its own and beats a template: no change is possible there. So:
for op,ex in(('==','a == 1'),('!=','(a != 1) + 1'),('<','(a < 1) + 1'),('>=','a >= 1')):
    add(f'o enumeration {op} integer',A(f'template <class E> int operator{op}(E, int) {{ return 7; }}'),L(f'inline int f() {{ return {ex}; }}'))
add('o != integer through a rewritten ==',A('template <class E> bool operator==(E, int) { return false; }'),L('inline int f() { return (a != 1) + 1; }'),min=20)
add('o < integer through <=>',A('struct O { friend bool operator<(O, int) { return true; } };\ntemplate <class E> O operator<=>(E, int) { return O(); }'),L('inline int f() { return (a < 1) + 1; }'),min=20)
add('n defaulted == of a member with a conversion',A('template <class T> constexpr bool operator==(const T &, const T &) { return false; }'),L('struct S { M m; bool operator==(const S &) const = default; };\ninline int f() { return (S() == S()) + 1; }','struct M { int v = 1; constexpr operator int() const { return v; } };'),min=20)
add('n defaulted == of a member, other user operator',A('template <class T> constexpr bool operator==(const T &, const T &) { return false; }'),L('constexpr bool operator==(const B &, const B &) { return true; }\nstruct S { R m; bool operator==(const S &) const = default; };\ninline int f() { return (S() == S()) + 1; }','struct B {};\nstruct R : B {};'),min=20)
add('n defaulted <=> of a member with a conversion',A('template <class T> constexpr std::strong_ordering operator<=>(const T &, const T &) { return std::strong_ordering::less; }'),L('struct S { M m; std::strong_ordering operator<=>(const S &) const = default; };\ninline int f() { return (S() < S()) + 1; }','struct M { int v = 1; constexpr operator int() const { return v; } };'),min=20,pre='#include <compare>\n')
add('n co_await control, acme empty',A('struct Q {};'),L('inline W operator co_await(const B &) { return W{1}; }\ninline X c() { co_return co_await S(); }\ninline int f() { X x = c(); return x.h.promise().v; }','struct B {};\nstruct S : B {};'),min=20,pre='#include <coroutine>\n'+CO)
# range-for: the hidden operators on an iterator of the program's own
for op,a,body in(('!=','template <class T> bool operator!=(const T &a, const T &b) { return a.p + 1 != b.p; }','inline bool operator!=(const B &a, const B &b) { return a.p != b.p; }\ninline int operator*(const B &a) { return *a.p; }\ninline B &operator++(B &a) { ++a.p; return a; }'),('*','template <class T> int operator*(const T &) { return 7; }','inline bool operator!=(const B &a, const B &b) { return a.p != b.p; }\ninline int operator*(const B &a) { return *a.p; }\ninline B &operator++(B &a) { ++a.p; return a; }'),('++','template <class T> T &operator++(T &a) { a.p += 2; return a; }','inline bool operator!=(const B &a, const B &b) { return a.p != b.p; }\ninline int operator*(const B &a) { return *a.p; }\ninline B &operator++(B &a) { ++a.p; return a; }')):
    for w,t in(('',0),(', in a template',1)):
        fn='template <class T> int u(T r) { '+F+' }\ninline int f() { return u(R()); }' if t else 'inline int f() { R r; '+F+' }'
        add(f'r iterator {op}{w}',A(a),L(body+'\ninline int d[4] = {1, 1, 1, 1};\nstruct R { It begin() const { It i; i.p = d; return i; } It end() const { It i; i.p = d + 4; return i; } };\n'+fn,'struct B { const int *p; };\nstruct It : B {};'))
