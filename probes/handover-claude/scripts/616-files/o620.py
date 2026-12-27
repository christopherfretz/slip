"""one program per cause that marks a unit as a whole: the marked function's own meaning changes, 7 -> 50 (WP-616's input). STDX selects the standard."""
from o611 import R,M
from o614 import H
P={}
H=H+'template<class T> struct Q0T { using t = E; };\ntemplate<class T> using Q0 = typename Q0T<T>::t;\n'
S='(sizeof(f(E{}, 0)) == 1 ? 7 : 50)'
D='(sizeof(f(Q0<T>{}, 0)) == 1 ? 7 : 50)'
ID='template<class T> constexpr T id(T t) { return t; }\n'
U={
'vla':'int h(int n) { int a[n]; a[0] = 1; return a[0] * @; }\nint g() { return h(3); }\n',
'elaborated':'int g() { struct Q* p = nullptr; return p ? 1 : @; }\n',
'conversion_name':ID+'struct Y { operator int() const { return 1; } };\ntemplate<class T, class V> int h(T t, V v) { return t.operator decltype(id(V()))() * @; }\nint g() { return h(Y(), 1); }\n',
'pseudo_dtor':'struct X { int a; };\ntemplate<class T> int h(T* p) { p->T::~T(); return @; }\nint g() { int x = 0; return h(&x); }\n',
'pseudo_dtor_class':'struct X { int a; };\ntemplate<class T> int h(T* p) { p->T::~T(); return @; }\nint g() { static X x; return h(&x); }\n',
'using_enum':'template<int N> struct Bq { enum En { E1 = 1 }; };\ntemplate<class T> int h(T) { using enum Bq<sizeof(sizeof(T))>::En; return E1 * @; }\nint g() { return h(1); }\n',
'using_enum_plain':'enum class K { a = 1 };\nint g() { using enum K; return int(a) * @; }\n',
'stmt_expr_bound':'int g() { char b[({ struct L { static constexpr int m() { return 1; } }; L::m(); })]; return sizeof(b) * @; }\n',
'choose_expr':'template<class T> struct K { decltype(__builtin_choose_expr(1, (T*)0, (T*)0)) p = nullptr; int v = @; };\nint g() { return K<int>().v; }\n',
'bit_int':'template<class T> int h(T, _BitInt(sizeof(T) * 8) b) { return int(b) * @; }\nint g() { return h(1, (_BitInt(32))1); }\n',
'bit_int_plain':'int h(_BitInt(32) b) { return int(b) * @; }\nint g() { return h(1); }\n',
'enum_underlying':ID+'template<class T> struct K { enum class En : decltype(id(T())) { a = @ }; };\nint g() { return int(K<int>::En::a); }\n',
'profile':ID+'template<class T> int h(T) { struct L { void k() noexcept(noexcept(id(T()))) { } }; L().k(); return @; }\nint g() { return h(1); }\n',
'spec_args':'template<class T> struct K { template<int> static int h() { return 0; } template<> int h<int(sizeof(T))>() { return @; } };\nint g() { return K<int>::template h<4>(); }\n',
'align_decl':'typedef int A __attribute__((aligned(@ == 7 ? 8 : 16)));\nstruct Q { char c; A a; };\ntypedef int A __attribute__((aligned(4)));\nint g() { return sizeof(Q) == 16 ? 7 : 50; }\n',
'align_decl_plain':'typedef int A __attribute__((aligned(@ == 7 ? 8 : 16)));\nstruct Q { char c; A a; };\nint g() { return sizeof(Q) == 16 ? 7 : 50; }\n',
'compound_literal':'int* v = (int[]){ @, 2 };\nint g() { return v[0]; }\n',
'compound_literal_call':'int k() { return @; }\nint* v = (int[]){ 7, 2 };\nint g() { return k() + v[0] - 7; }\n',
'closure_enumerator':'enum En { a = [] { return @; }() };\nint g() { return a; }\n',
'deferred_spec':'struct M7 { ~M7() { } };\nint g() { struct L { M7 m; ~L() = default; }; int r = @; { L l; } return r; }\n',
'deferred_spec_unused':'struct M7 { ~M7() { } };\nint g() { struct L { M7 m; ~L() = default; }; return sizeof(L*) == 8 ? @ : 0; }\n',
'dependent_lambda':'template<class T> int h(T t) { decltype([](T) { return @; }) x; return x(t); }\nint g() { return h(1); }\n',
'lambda_in_key':'template<class T> int h(T t, decltype([](T) { return 1; })* p = nullptr) { return p ? 0 : @; }\nint g() { return h(1); }\n',
'attr_lib':'#pragma comment(lib, "m")\nint g() { return @; }\n',
'vla_t':'template<class T> int h(T n) { int a[n]; a[0] = 1; return a[0] * %; }\nint g() { return h(3); }\n',
'elaborated_t':'template<class T> int h(T) { struct Q* p = nullptr; return p ? 1 : %; }\nint g() { return h(3); }\n',
'stmt_expr_bound_t':'template<class T> int h(T) { char b[({ struct L { static constexpr int m() { return 1; } }; L::m(); })]; return sizeof(b) * %; }\nint g() { return h(3); }\n',
'pseudo_dtor_t':'template<class T> int h(T* p) { p->T::~T(); return %; }\nint g() { int x = 0; return h(&x); }\n',
'bit_int_t':'template<class T> int h(T, _BitInt(sizeof(T) * 8) b) { return int(b) * %; }\nint g() { return h(1, (_BitInt(32))1); }\n',
'profile_t':ID+'template<class T> int h(T) { struct L { void k() noexcept(noexcept(id(T()))) { } }; L().k(); return %; }\nint g() { return h(1); }\n',
'using_enum_t':'template<int N> struct Bq { enum En { E1 = 1 }; };\ntemplate<class T> int h(T) { using enum Bq<sizeof(sizeof(T))>::En; return E1 * %; }\nint g() { return h(1); }\n',
'deferred_spec_t':'struct M7 { ~M7() { } };\ntemplate<class T> int h(T) { struct L { M7 m; ~L() = default; }; return sizeof(L*) == 8 ? % : 0; }\nint g() { return h(1); }\n',
'align_field_t':'template<class T> struct K { typedef T A __attribute__((aligned(% == 7 ? 8 : 16))); struct Q { char c; A a; }; };\nint g() { return sizeof(K<int>::Q) == 16 ? 7 : 50; }\n',
'control_t':'template<class T> int h(T) { return %; }\nint g() { return h(1); }\n',
'control':'int g() { return @; }\n',
}
for n,u in U.items():
    P[n]=(R,{'a.cpp':H+u.replace('@',S).replace('%',D)+M})
