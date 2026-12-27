"""WP-619 attack 2: programs aimed at ONE of the three causes (n_: no-account, r_: row-unresolved, u_: using-enum, c_: the relation between constraints). main() returns 7 before."""
from attack_t import one as _one, A, CH, SE, SS, FB, QQ
P={}
def one(n,src,pol='',std='c++20'): P[n]=(('llvm::sys','llvm::msys'),{'m.cpp':src,'STD':std,'POLICY':pol})
E1='llvm::sys::E{}'
# no account: the check of an abbreviated template flips, consumer is a value
K=A+'template <class T> struct S { int h(auto) requires (requires (T t) { hit(t); }) { return 1; } };\ntemplate <class T> concept K = requires (S<T> s) { s.h(1); };\n'
one('n_value',K+'int main() { return K<llvm::sys::E> ? 7 : 50; }\n',SE)
one('n_if',K+'template <class T> int g() { if constexpr (K<T>) return 7; else return 50; }\nint main() { return g<llvm::sys::E>(); }\n',SE)
one('n_member',K+'template <class T> struct V { static constexpr int v = K<T> ? 7 : 50; };\nint main() { return V<llvm::sys::E>::v; }\n',SE)
one('n_array',K+'template <class T> struct V { char c[K<T> ? 7 : 50]; };\nint main() { return sizeof(V<llvm::sys::E>); }\n',SE)
one('n_ellipsis',A+'struct Z { template <class T> static int g(T t) { return h(t); } static int h(auto t) requires (requires { hit(t); }) { return 7; } static int h(...) { return 50; } };\nint main() { return Z::g('+E1+'); }\n',SE)
one('n_free',A+'int h(auto t) requires (requires { hit(t); }) { return 7; }\nint h(...) { return 50; }\ntemplate <class T> int g(T t) { return h(t); }\nint main() { return g('+E1+'); }\n',SE)
one('n_free_plain',A+'int h(auto t) requires (requires { hit(t); }) { return 7; }\nint h(...) { return 50; }\nint main() { return h('+E1+'); }\n',SE)
one('n_not',A+'int h(auto t) requires (!requires { hit(t); }) { return 50; }\nint h(...) { return 7; }\ntemplate <class T> int g(T t) { return h(t); }\nint main() { return g('+E1+'); }\n',SE)
one('n_lambda',A+'template <class T> int g(T t) { auto l = [](auto u) requires (requires { hit(u); }) { return 7; }; if constexpr (requires { l(t); }) return 7; else return 50; }\nint main() { return g('+E1+'); }\n',SE)
one('n_eq',A+'template <class T> struct P { int v; bool operator<=>(const P&) const requires (requires (T t) { hit(t); }) = default; };\ntemplate <class T> int g() { if constexpr (requires (P<T> p) { p == p; }) return 7; else return 50; }\nint main() { return g<llvm::sys::E>(); }\n',SE)
# equal answer of a check without an account, another function chosen inside it
one('n_same',FB+'int h(auto t) requires (requires { hit(t); }) { return 7; }\nint main() { return h('+E1+'); }\n',SE)
one('n_same_used',FB+'int h(auto t) requires (requires { hit(t); }) { return hit(t); }\nint main() { return h('+E1+'); }\n',SE)
one('n_same_deduced',FB.replace('int hit(const E&)','char hit(const E&)')+'auto h(auto t) requires (requires { hit(t); }) { return sizeof(hit(t)); }\nint main() { return h('+E1+') == 1 ? 7 : 50; }\n',SE)
# the check chooses another function, whose instantiation defines a friend that is asked for later
INJ='struct Tag { friend constexpr int flag(Tag); };\ntemplate <class T> struct Inj { friend constexpr int flag(Tag) { return 1; } };\nnamespace fb { struct B { }; template <class T> constexpr int hit(const T&) { return sizeof(Inj<T>); } }\nnamespace llvm { namespace sys { struct E : fb::B { }; constexpr int hit(const E&) { return 1; } } }\n'
one('n_inject',INJ+'int h(auto t) requires (hit(decltype(t){}) == 1) { return 0; }\ntemplate <class T> int g() { if constexpr (requires { typename Inj<T*>; requires noexcept(flag(Tag{})) ; }) return 50; else return 7; }\nint main() { h('+E1+'); return g<int>(); }\n',SE)
one('n_inject_c',INJ+'template <class T> concept C1 = hit(T{}) == 1;\ntemplate <C1 T> int h(T t) { return 0; }\ntemplate <class T> int g() { if constexpr (noexcept(flag(T{}))) return 50; else return 7; }\nint main() { h('+E1+'); return g<Tag>(); }\n',SE)
# rows unresolved: flips and equal answers whose consumer is a value
one('r_value',A+'template <class T> concept C = requires (T t) { typename T::nope; } || requires (T t) { hit(t); };\ntemplate <class T> struct V { static constexpr int v = C<T> ? 7 : 50; };\nint main() { return V<llvm::sys::E>::v; }\n',SE)
one('r_array',A+'template <class T> concept C = requires (T t) { typename T::nope; } || requires (T t) { hit(t); };\ntemplate <class T> struct V { char c[C<T> ? 7 : 50]; };\nint main() { return sizeof(V<llvm::sys::E>); }\n',SE)
one('r_not',A+'template <class T> concept N = !requires (T t) { hit(t); };\ntemplate <class T> concept C = N<T> || requires (T t) { typename T::nope; };\ntemplate <class T> int g() { if constexpr (C<T>) return 50; else return 7; }\nint main() { return g<llvm::sys::E>(); }\n',SE)
one('r_ellipsis',A+'template <class T> concept C = requires { typename T::nope; } || requires (T t) { hit(t); };\ntemplate <class T> requires C<T> int h(T) { return 7; }\nint h(...) { return 50; }\ntemplate <class T> int g(T t) { return h(t); }\nint main() { return g('+E1+'); }\n',SE)
one('r_other_name',A+'template <class T> concept C = requires (T t) { hit(t); nope(t); };\ntemplate <class T> int g(T t) { if constexpr (C<T>) return 50; else return 7; }\nint main() { return g('+E1+'); }\n',SE)
one('r_ambig','namespace fb { struct B { }; int hit(const B&, int); }\nnamespace llvm { namespace sys { struct E : fb::B { }; inline int hit(const E&, long) { return 1; } } }\ntemplate <class T> concept C = requires (T t) { hit(t, 1); };\ntemplate <class T> int g(T) { return C<T> ? 50 : 7; }\nint main() { return g('+E1+'); }\n',SE)
# the relation between constraints: the concept named by a moved template changes, all answers stay true
SW='namespace llvm { template <class T> concept K = sizeof(T) > 0; template <class T> concept J = K<T> && sizeof(T) < 99;\nnamespace msys { template <class T> concept K = J<T> && sizeof(T) < 98; }\nnamespace sys { %s } }\nint main() { return llvm::sys::h(1); }\n'
one('c_swap_abbr',SW%'inline int h(K auto) { return 50; } inline int h(J auto) { return 7; }')
one('c_swap',SW%'template <K T> int h(T) { return 50; } template <J T> int h(T) { return 7; }')
one('c_swap_req',SW%'inline int h(auto t) requires K<decltype(t)> { return 50; } inline int h(auto t) requires J<decltype(t)> { return 7; }')
one('c_swap_unsat',(SW%'template <class T> requires (requires { typename T::nope; } || K<T>) int h(T) { return 50; } template <J T> int h(T) { return 7; }'))
# using enum: through an alias that names another enumeration after the move, through an instantiation-dependent qualifier
UA='int a = 50;\nnamespace llvm { enum class E1 { a = 7 }; enum class E2 { %s }; using A = E1; namespace msys { using A = E2; }\nnamespace sys { %s } }\n'
one('u_alias_swap',UA%('a = 50','template <class T> int k() { using enum A; return int(a); }')+'int main() { return llvm::sys::k<int>(); }\n')
one('u_alias_hide',UA%('z','template <class T> int k() { using enum A; return int(a); }')+'int main() { return llvm::sys::k<int>(); }\n')
one('u_alias_adl',('struct G { };\nint hit(G) { return 50; }\n'+UA%('z','template <class T> int k() { using enum A; if constexpr (requires (T t) { hit(t); }) return 50; else return 7; }')).replace('a = 7','hit = 7')+'int main() { return llvm::sys::k<G>(); }\n')
one('u_class_swap','namespace llvm { struct W { enum class X { a = 7 }; }; namespace msys { struct W { enum class X { a = 50 }; }; }\nnamespace sys { template <class T> int k() { using enum W::X; return int(a); } } }\nint main() { return llvm::sys::k<int>(); }\n')
QD='template <unsigned long N> struct Q { enum class X { a = N == 8 ? 7 : 50 }; };\n'
one('u_inst',FB+QD+'template <class T> int k() { using enum Q<sizeof(sizeof(hit(T{})))>::X; return int(a); }\nint main() { return k<llvm::sys::E>(); }\n',SE)
one('u_inst_gone',A+QD+'template <class T> int k() { using enum Q<sizeof(sizeof(hit(T{})))>::X; return int(a); }\nint main() { return k<llvm::sys::E>(); }\n',SE)
one('u_inst_lambda',FB+QD+'int main() { auto l = [](auto t) { using enum Q<sizeof(sizeof(hit(t)))>::X; return int(a); }; return l(llvm::sys::E{}); }\n',SE)
one('u_inst_inject',INJ+QD+'template <class T> int k() { using enum Q<sizeof(sizeof(char[hit(T{})]))>::X; return int(a); }\ntemplate <class T> int g() { if constexpr (noexcept(flag(T{}))) return 50; else return 7; }\nint main() { return k<llvm::sys::E>() == 7 ? g<Tag>() : 1; }\n',SE)
