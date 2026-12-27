"""Small programs for `python3 selftest.py`. P[name] = (read-only header, owned file, wrong image, right image or None, rest of the
program). In every wrong image a name goes from an entity that stays in `legacy` to the destination's own entity of the same name,
or an entity that moves takes the name of one the destination has."""
import re

P = {}
H = 'namespace legacy { %s }\nnamespace acme { %s }\n'


def add(name, stay, dest, own, use, right=None, lib='', pre='', expr='f()', outer=''):
    t = 'namespace {} {{ {} }}\n' + outer + 'int main() {{ return {}::{}; }}\n'
    P[name] = (pre + H % (stay, dest), t.format('legacy', own + use, 'legacy', expr), t.format('acme', own + use, 'acme', expr),
               right and t.format('acme', own + right, 'acme', expr), lib)


F = 'int h(int) { return 1; }', 'int h(int) { return 7; }'
add('function', *('inline ' + x for x in F), '', 'int f() { return h(1); }', 'int f() { return ::legacy::h(1); }')
add('function, body elsewhere', 'int h(int);', 'int h(int);', '', 'int f() { return h(1); }', 'int f() { return ::legacy::h(1); }', H % F)
add('variable, elsewhere', 'extern int v;', 'extern int v;', '', 'int f() { return v; }', 'int f() { return ::legacy::v; }', H % ('int v = 1;', 'int v = 7;'))
add('static member, elsewhere', 'struct S { static int n; };', 'struct S { static int n; };', '', 'int f() { return S::n; }', 'int f() { return ::legacy::S::n; }',
    H % ('struct S { static int n; }; int S::n = 1;', 'struct S { static int n; }; int S::n = 7;'))
add('type in a signature', 'struct A {};', 'struct A { char c[7]; };', '', 'int g(A *) { return sizeof(A); } int f() { return g(nullptr); }', 'int g(::legacy::A *) { return sizeof(::legacy::A); } int f() { return g(nullptr); }')
add('type in a signature, called', 'struct A {};', 'struct A {};', 'int ext(A *);', ' int f() { return ext(nullptr); }', None,
    'namespace legacy { struct A; } namespace acme { struct A; int ext(::legacy::A *) { return 1; } int ext(A *) { return 7; } } namespace legacy { int ext(A *) { return 1; } }\n')
add('template argument', 'struct A {};', 'struct A {};', '', 'int f() { return ::code<A>(); }', 'int f() { return ::code<::legacy::A>(); }', '',
    'template <class T> int code();\n', outer='', expr='f()')
P['template argument'] = (*P['template argument'][:4], 'template <class T> int code();\nnamespace legacy { struct A; }\nnamespace acme { struct A; }\ntemplate <> int code<legacy::A>() { return 1; }\ntemplate <> int code<acme::A>() { return 7; }\n')
add('function as a template argument', 'int h(int);', 'int h(int);', 'template <int (*G)(int)> int call() { return G(1); } ', 'int f() { return call<h>(); }', 'int f() { return call<::legacy::h>(); }', H % F)
add('operator', 'int operator+(X, int);', 'int operator+(X, int);', '', 'int f() { return X() + 1; }', 'int f() { return ::legacy::operator+(X(), 1); }',
    'struct X {};\n' + H % ('int operator+(X, int) { return 1; }', 'int operator+(X, int) { return 7; }'), 'struct X {};\n')
add('through a using-declaration', 'int h(int);', 'int h(int);', '', 'namespace in { using legacy::h; } int f() { return in::h(1); }', 'namespace in { using ::legacy::h; } int f() { return in::h(1); }', H % F)
P['through a using-declaration'] = (P['through a using-declaration'][0], P['through a using-declaration'][1], P['through a using-declaration'][2].replace('legacy::h', 'acme::h'), *P['through a using-declaration'][3:])
B = 'struct B { virtual int id() { return %d; } virtual ~B() {} };'
add('base class: vtable, type information', B % 1, B % 7, '', 'struct D : B {}; int f() { D d; B *b = &d; return b->id(); }', 'struct D : ::legacy::B {}; int f() { D d; ::legacy::B *b = &d; return b->id(); }')
add('overload of a name that moves', 'int h(int);', 'int h(int);', 'int h(long) { return 2; } ', 'int f() { return h(1); }', 'int f() { return ::legacy::h(1); }', H % F)
add('overload with a class, of a name that moves', 'int h(const X &);', 'int h(const X &);', 'int h(long) { return 2; } ', 'int f() { return h(X()); }', 'int f() { return ::legacy::h(X()); }',
    'struct X {};\n' + H % ('int h(const X &) { return 1; }', 'int h(const X &) { return 7; }'), 'struct X {};\n')
for n, d, own, use, lib in (('two functions become one', 'int g(int);', 'int g(int) { return 7; } ', 'int f() { return ::acme::g(1); }', 'namespace acme { __attribute__((weak)) int g(int) { return 1; } }\n'),
                            ('two variables become one', 'extern int g;', 'int g = 7; ', 'int f() { return ::acme::g; }', 'namespace acme { extern int g; __attribute__((weak)) int g = 1; }\n')):
    add(n, '', d, own, use, None, lib)
# Start-up order: `hit` of the destination is a candidate only after the move, and trying it makes K<char> and with it St<char>::v first.
O = '''inline int first = 0;
inline int say(int size) { if (!first) first = size; return 7; }
template <class T> struct St { static int v; };
template <class T> int St<T>::v = say(sizeof(T));
template <class T> struct K { static constexpr int *p = &St<T>::v; char c[p ? 1 : 2]; };
template <class T> concept C = !requires (T t) { hit(t); };
'''
Q = 'namespace legacy { struct E { int v; }; }\nstatic_assert(C<legacy::E>);\nint *pa = &St<long>::v;\nint z = sizeof(K<char>);\nint main() { return first; }\n'
P['start-up order of two instantiated variables'] = (O + 'namespace acme { int hit(const K<char> &); }\n', Q, Q.replace('legacy', 'acme'), None, '', 20)
P['start-up order, nothing to find in the destination'] = (O, Q, None, Q.replace('legacy', 'acme'), '', 20)
T = 'namespace legacy { enum E { a = 1, b = 2 }; template <class T> E operator&(T x, T y) { return E(int(x) & int(y)); } template <class T> bool operator<(T x, T y) { return int(x) < int(y); } }\nint main() { return legacy::operator&<legacy::E>(legacy::a, legacy::b) + legacy::operator< <legacy::E>(legacy::a, legacy::b); }\n'
P['template operators'] = ('', T, None, T.replace('legacy', 'acme'), '')
# The next five change the order of two initialisers through a call that is never emitted. `verify` with equal rows accepts the first,
# and the engine published the other four. Each has its control: the same program, nothing in the destination.
for n, (dep, src) in {
    'a conversion tried by a failed requirement': ('''template <class T, class U> struct dep_s { using type = U; };
template <class T, class U> using dep_t = typename dep_s<T, U>::type;
template <class T> T &&dv();
template <bool B> struct bt { using type = int; static constexpr bool value = true; };
inline int n = 7;
template <class T> struct St { static int v; };
template <class T> int St<T>::v = (n = sizeof(T) == 4 ? 50 : 7);
template <class T> struct K { static constexpr int *p = &St<dep_t<T, long>>::v; char c[p ? 1 : 2]; };
template <class T> struct K0 { char c[1]; };
template <class T> constexpr bool empty() { return __is_empty(T); }
template <class T> struct Em { static constexpr bool value = empty<T>(); };
template <class T> concept C = !Em<T>::value && !requires (T t) { hit(t); };
namespace legacy {  }
namespace acme { int hit(const K<int>&); }
''', '''namespace legacy { struct E { int v; }; }
static_assert(C<legacy::E>);
int *pa = &St<int>::v; int *pb = &St<long>::v; int z = sizeof(K<int>);
int main() { return n; }
'''),
    'a constraint on a constructor template': ('''template <class T, class U> struct dep_s { using type = U; };
template <class T, class U> using dep_t = typename dep_s<T, U>::type;
template <class T> T &&dv();
template <bool B> struct bt { using type = int; static constexpr bool value = true; };
inline int n = 7;
template <class T> struct St { static int v; };
template <class T> int St<T>::v = (n = sizeof(T) == 4 ? 50 : 7);
template <class T> struct K { static constexpr int *p = &St<dep_t<T, long>>::v; char c[p ? 1 : 2]; };
template <class T> struct K0 { char c[1]; };
template <class T> struct S1 { };
template <class T> constexpr bool empty() { return __is_empty(T); }
template <class T> struct Em { static constexpr bool value = empty<T>(); };
template <class T> struct Bx { };
int hit(...); int hit(const Bx<int>&);
template <class U> constexpr int VI = sizeof(hit(dv<U>()));
struct Mm { Mm(); template <class U> requires (VI<U> == 77) Mm(const U&); };
template <class T> concept C = !requires (T t) { Mm(t); };
namespace legacy { }
namespace acme { int hit(const K<int>&); }
''', '''namespace legacy { struct E { int v; }; }
static_assert(C<legacy::E>);
int *pa = &St<int>::v; int *pb = &St<long>::v; int z = sizeof(K<int>);
int main() { return n; }
'''),
    'an unevaluated call beside the constraint': ('''template <class T, class U> struct dep_s { using type = U; };
template <class T, class U> using dep_t = typename dep_s<T, U>::type;
template <class T> T &&dv();
template <bool B> struct bt { using type = int; static constexpr bool value = true; };
inline int n = 7;
template <class T> struct St { static int v; };
template <class T> int St<T>::v = (n = sizeof(T) == 4 ? 50 : 7);
template <class T> struct K { static constexpr int *p = &St<dep_t<T, long>>::v; char c[p ? 1 : 2]; };
template <class T> struct K0 { char c[1]; };
template <class T> struct S1 { };
template <class T> constexpr bool empty() { return __is_empty(T); }
template <class T> struct Em { static constexpr bool value = empty<T>(); };
template <class T> struct Bx { };
int hit(...); int hit(const Bx<int>&);
namespace legacy { }
namespace acme { int hit(const K<int>&); }
''', '''namespace legacy { struct E { int v; }; }
inline int q = sizeof(hit(legacy::E{}));
template <class T> concept C = sizeof(T) == 4;
static_assert(C<legacy::E>);
int *pa = &St<int>::v; int *pb = &St<long>::v; int z = sizeof(K<int>);
int main() { return n; }
'''),
    'a requirement in a return type, static member': ('''template <class T, class U> struct dep_s { using type = U; };
template <class T, class U> using dep_t = typename dep_s<T, U>::type;
template <class T> T &&dv();
template <bool B> struct bt { using type = int; static constexpr bool value = true; };
inline int n = 7;
template <class T> struct St { static int v; };
template <class T> int St<T>::v = (n = sizeof(T) == 4 ? 50 : 7);
template <class T> struct K { static constexpr int *p = &St<dep_t<T, long>>::v; char c[p ? 1 : 2]; };
template <class T> struct Bx { };
int hit(...); int hit(const Bx<int>&);
template <class T> auto q(T) -> bt<(requires (T t) { hit(t); })>;
template <class T> concept C = requires (T t) { q(t); };
namespace legacy { }
namespace acme { inline constexpr int hit(const K<int>&) { return 1; } }
''', '''namespace legacy { struct E { int v; }; }
static_assert(C<legacy::E>);
int *pa = &St<int>::v; int *pb = &St<long>::v; int z = sizeof(K<int>);
int main() { return n; }
'''),
    'a requirement in a return type, variable template': ('''template <class T, class U> struct dep_s { using type = U; };
template <class T, class U> using dep_t = typename dep_s<T, U>::type;
template <class T> T &&dv();
template <bool B> struct bt { using type = int; static constexpr bool value = true; };
inline int n = 7;
template <class T> int vt = (n = sizeof(T) == 4 ? 50 : 7);
template <class T> auto touch() { return &vt<T>; }
template <class T> struct K { char c[sizeof(touch<dep_t<T, long>>())]; };
template <class T> struct Bx { };
int hit(...); int hit(const Bx<int>&);
template <class T> auto q(T) -> bt<(requires (T t) { hit(t); })>;
template <class T> concept C = requires (T t) { q(t); };
namespace legacy { }
namespace acme { inline constexpr int hit(const K<int>&) { return 1; } }
''', '''namespace legacy { struct E { int v; }; }
static_assert(C<legacy::E>);
int *pa = &vt<int>; int *pb = &vt<long>; int z = sizeof(K<int>);
int main() { return n; }
'''),
}.items():
    P[n] = (dep, src, src.replace('legacy', 'acme'), None, '', 20)
    P[n + ', nothing in the destination'] = (re.sub(r'namespace acme \{.*\}\n', '', dep), src, None, src.replace('legacy', 'acme'), '', 20)
