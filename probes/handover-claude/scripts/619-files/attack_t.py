"""WP-619 attack: satisfaction rows and `using enum` when only a part of llvm::sys moves to llvm::msys (policy `stay`). main() returns 7 before."""
R=('llvm::sys','llvm::msys'); P={}
def one(n,src,pol='',std='c++20'): P[n]=(R,{'m.cpp':src,'STD':std,'POLICY':pol})
SE='stay llvm::sys::E\n'; SS='stay llvm::sys::s\n'
A='namespace llvm { namespace sys { struct E { int v; }; inline int hit(const E&) { return 1; } inline int s() { return 0; } } }\n'
CH='template <class T> concept C = requires (T t) { hit(t); };\n'
V='int main() { return %s ? 7 : 50; }\n'
# satisfaction flips: the class stays, its function moves (argument-dependent lookup)
one('f_adl',A+CH+V%'C<llvm::sys::E>',SE)
one('f_adl_not',A+CH+V%'!C<llvm::sys::E> == false',SE)
one('f_adl_fn',A+CH+'template <class T> int h(T) { return 50; }\ntemplate <C T> int h(T) { return 7; }\nint main() { return h(llvm::sys::E{}); }\n',SE)
one('f_adl_abbr',A+CH+'int h(auto) { return 50; }\nint h(C auto) { return 7; }\nint main() { return h(llvm::sys::E{}); }\n',SE)
one('f_adl_member',A+CH+'template <class T> struct S { int h() { return 50; } int h() requires C<T> { return 7; } };\nint main() { return S<llvm::sys::E>().h(); }\n',SE)
one('f_adl_spec',A+CH+'template <class T> struct S { static constexpr int v = 50; };\ntemplate <C T> struct S<T> { static constexpr int v = 7; };\nint main() { return S<llvm::sys::E>::v; }\n',SE)
one('f_adl_if',A+'template <class T> int h(T t) { if constexpr (requires { hit(t); }) return 7; else return 50; }\nint main() { return h(llvm::sys::E{}); }\n',SE)
one('f_adl_nested',A+'template <class T> concept C = requires (T t) { requires requires { hit(t); }; };\n'+V%'C<llvm::sys::E>',SE)
one('f_adl_decltype',A+'template <class T> concept C = requires { typename T::nope; } || sizeof(decltype(hit(T{}))) == 4;\n'+V%'C<llvm::sys::E>',SE)
# abbreviated member template with a trailing requires-clause: the front end keeps no account
AB=A+'template <class T> concept Any = true;\n'+CH
one('n_abbr_flip',AB+'template <class T> struct S { int h(Any auto) { return 50; } int h(Any auto) requires C<T> { return 7; } };\nint main() { return S<llvm::sys::E>().h(1); }\n',SE)
one('n_abbr_req',AB+'template <class T> struct S { int h(Any auto) requires (!requires (T t) { hit(t); }) { return 50; } int h(Any auto) requires (requires (T t) { hit(t); }) { return 7; } };\nint main() { return S<llvm::sys::E>().h(1); }\n',SE)
FB='namespace fb { struct B { }; template <class T> int hit(const T&) { return 50; } }\nnamespace llvm { namespace sys { struct E : fb::B { }; inline int hit(const E&) { return 7; } } }\n'
one('n_abbr_value',FB+'template <class T> concept Any = true;\ntemplate <class T> constexpr int sz(T t) { return sizeof(hit(t)); }\ntemplate <class T> struct S { int h(Any auto) requires (sz(T{}) == 4) { return hit(T{}); } };\nint main() { return S<llvm::sys::E>().h(1); }\n',SE)
one('n_abbr_const','namespace fb { struct B { }; template <class T> constexpr int hit(const T&) { return 50; } }\nnamespace llvm { namespace sys { struct E : fb::B { }; constexpr int hit(const E&) { return 7; } } }\ntemplate <class T> concept Any = true;\ntemplate <class T> constexpr int val(T t) { return hit(t); }\ntemplate <class T> struct S { int h(Any auto) requires (val(T{}) == 7) { return 7; } int h(Any auto) requires (val(T{}) != 7) { return 50; } };\nint main() { return S<llvm::sys::E>().h(1); }\n',SE)
one('n_abbr_ok','template <class T> concept Any = true;\ntemplate <class T> struct S { static constexpr bool big = sizeof(T) > 4; int h(Any auto) requires (!big) { return 7; } int h(Any auto) requires (big) { return 50; } };\nnamespace llvm { namespace sys { struct E { int v; }; } }\nint main() { return S<llvm::sys::E>().h(1); }\n')
# result equal, candidate differs
one('c_same_sat',FB+CH+'template <C T> int h(T t) { return hit(t); }\nint main() { return h(llvm::sys::E{}); }\n',SE)
one('c_same_sat_unev',FB+CH+'int n = 0;\ntemplate <C T> int h(T t) { return sizeof(hit(t)) == 4 ? 7 : 50; }\nint main() { return h(llvm::sys::E{}); }\n',SE)
one('c_ret',FB.replace('int hit(const E&)','char hit(const E&)')+'template <class T> concept C = requires (T t) { hit(t); };\ntemplate <C T> int h(T t) { return sizeof(hit(t)) == 1 ? 7 : 50; }\nint main() { return h(llvm::sys::E{}); }\n',SE)
one('c_unsat_both',FB+'template <class T> concept C = requires (T t) { hit(t); typename T::nope; };\ntemplate <class T> int h(T t) { if constexpr (C<T>) return 50; else return hit(t); }\nint main() { return h(llvm::sys::E{}); }\n',SE)
one('c_unsat_or',FB+'template <class T> concept P1 = requires (T t) { typename T::nope; hit(t); };\ntemplate <class T> concept P2 = requires (T t) { typename T::nada; } || sizeof(hit(T{})) == 4;\ntemplate <class T> int h(T t) { if constexpr (!P1<T> && P2<T>) return hit(t); else return 50; }\nint main() { return h(llvm::sys::E{}); }\n',SE)
one('c_subsume',A+'template <class T> concept N = requires { typename T::nope; };\ntemplate <class T> concept H = requires (T t) { hit(t); };\ntemplate <class T> concept L = N<T> || H<T>;\ntemplate <class T> concept K = N<T> || sizeof(T) == 4;\ntemplate <class T> int h(T) { return 1; }\ntemplate <class T> requires K<T> int h(T) { return 50; }\ntemplate <class T> requires (K<T> && L<T>) int h(T) { return 7; }\nint main() { return h(llvm::sys::E{}); }\n',SE)
# unresolved on one side only, answer equal: a right image
one('o_loses',A+'template <class T> concept C = requires (T t) { hit(t); typename T::nope; };\n'+V%'!C<llvm::sys::E>',SE)
one('o_loses_after',A+'template <class T> concept C = requires (T t) { typename T::nope; hit(t); };\n'+V%'!C<llvm::sys::E>',SE)
# the failing row is the same on both sides, and the moved thing is what fails
one('s_novia','namespace llvm { namespace sys { struct E { int v; }; inline int hit(const E&, int) { return 1; } } }\n'+CH+V%'!C<llvm::sys::E>',SE)
one('s_novia_all','namespace llvm { namespace sys { struct E { int v; }; inline int hit(const E&, int) { return 1; } } }\n'+CH+V%'!C<llvm::sys::E>')
one('s_gain','namespace llvm { namespace msys { struct M { }; } namespace sys { inline int hit(const msys::M&) { return 1; } } }\n'+CH+V%'!C<llvm::msys::M>')
one('s_gain_fn','namespace llvm { namespace msys { struct M { }; } namespace sys { inline int hit(const msys::M&) { return 1; } } }\n'+CH+'int h(auto) { return 7; }\nint h(C auto) { return 50; }\nint main() { return h(llvm::msys::M{}); }\n')
# through a using-directive kept alive by a stayer
D='struct G { int v; };\nnamespace fb { template <class T> char hit(const T&) { return 0; } }\nnamespace llvm { namespace sys { inline int hit(const G&) { return 1; } inline int s() { return 0; } } }\nusing namespace fb; using namespace llvm::sys;\n'
one('d_dir_size',D+'template <class T> concept C = requires (T t) { requires sizeof(hit(t)) == 4; };\n'+V%'C<G>',SS)
one('d_dir_qual','namespace llvm { namespace sys { inline int hit(int) { return 1; } inline int s() { return 0; } } }\nnamespace w { using namespace llvm::sys; }\ntemplate <class T> concept C = requires (T t) { w::hit(t); };\n'+V%'C<int>',SS)
one('d_dir_none','struct G { int v; };\nnamespace llvm { namespace sys { inline int hit(const G&) { return 1; } inline int s() { return 0; } } }\nusing namespace llvm::sys;\n'+CH+V%'C<G>',SS)
# using enum of a moved enumeration, in templated bodies
U='enum class Color { b, a };\nnamespace llvm { namespace sys { enum class Color { a, b }; inline int s() { return 0; }\n%s } }\n'
one('u_stay_fn',U%'template <class T> int k() { using enum Color; return int(a) == 0 ? 7 : 50; }'+'int main() { return llvm::sys::k<int>(); }\n','stay llvm::sys::k\n')
one('u_qual',U%''+'template <class T> int k() { using enum llvm::sys::Color; return int(a) == 0 ? 7 : 50; }\nint main() { return k<int>(); }\n')
one('u_dir','namespace fb { enum class Color2 { b, a }; }\n'+U%''+'template <class T> int k() { using namespace llvm::sys; using enum llvm::sys::Color; return int(a) == 0 ? 7 : 50; }\nint main() { return k<int>(); }\n',SS)
one('u_hides','int a = 50;\nnamespace llvm { namespace sys { enum class Color { a = 7, b }; } }\ntemplate <class T> int k() { using enum llvm::sys::Color; return int(a); }\nint main() { return k<int>(); }\n')
QQ='namespace fb { struct B { }; template <class T> char hit(const T&) { return 0; } }\nnamespace llvm { namespace sys { struct E : fb::B { }; inline int hit(const E&) { return 1; } } }\ntemplate <int N> struct Q { enum class X { a = N == 4 ? 7 : 50 }; };\n'
one('u_operand',QQ+'template <class T> int k() { using enum Q<sizeof(hit(llvm::sys::E{}))>::X; return int(a); }\nint main() { return k<int>(); }\n',SE)
one('u_operand_same',QQ+'template <class T> int k() { using enum Q<sizeof(sizeof(hit(llvm::sys::E{}))) / 2>::X; return int(a); }\nint main() { return k<int>(); }\n',SE)
one('u_alias','namespace llvm { namespace sys { enum class Color { a = 7, b }; using CC = Color; } }\ntemplate <class T> int k() { using enum llvm::sys::CC; return int(a); }\nint main() { return k<int>(); }\n')
