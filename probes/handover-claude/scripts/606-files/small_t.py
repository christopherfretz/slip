R=('legacy','acme'); P={}
T='namespace legacy { int f() { return 7; } }\nint main() { return legacy::f(); }\n'
def a(n,s,std='c++20',m=T): P[n]=(R,{'m.cpp':s+m,'STD':std})
a('sat_type','template <class T> concept C = requires { typename T::x; };\nstruct S {};\nstatic_assert(!C<S>);\n')
a('sat_expr','template <class T> concept C = requires (T t) { t.x(); };\nstruct S {};\nstatic_assert(!C<S>);\n')
a('sat_adl','template <class T> concept C = requires (T t) { imove(t); };\nstruct S {};\nstatic_assert(!C<S>);\n')
a('sat_adl_poison','void imove();\ntemplate <class T> concept C = requires (T t) { imove(t); };\nstruct S {};\nstatic_assert(!C<S>);\n')
a('sat_yes','template <class T> concept C = requires { typename T::x; };\nstruct S { using x = int; };\nstatic_assert(C<S>);\n')
a('sat_op','template <class T> concept C = requires (T t) { t + t; };\nstruct S {};\nstatic_assert(!C<S>);\n')
a('sat_sfinae17','template <class T, class = void> struct C { static constexpr bool v = false; };\ntemplate <class T> struct C<T, __void_t(typename T::x)> { };\nstruct S {};\n','c++17')
P['sat_sfinae17'][1]['m.cpp']='template <class...> using V = void;\ntemplate <class T, class = void> struct C { static constexpr bool v = false; };\ntemplate <class T> struct C<T, V<typename T::x>> { static constexpr bool v = true; };\nstruct S {};\nstatic_assert(!C<S>::v);\n'+T
a('ue','enum class E { a, b };\ntemplate <class T> int h(E e) { using enum E; return e == a; }\n')
a('sat_mover','namespace legacy { struct S {}; }\ntemplate <class T> concept C = requires { typename T::x; };\nstatic_assert(!C<legacy::S>);\n')
a('allow_typedef','typedef int A __attribute__((aligned(16)));\nstruct B { typedef B A2 __attribute__((aligned(__alignof__(int)))); };\n','c++17')
