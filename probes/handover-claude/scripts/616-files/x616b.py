"""the two cured causes: `n` changes meaning (7 -> 50), `n.r` the same marker beside the same movers"""
import t616
from t616 import H,S,D,R,M
P={}
Z='template<class T> struct Z { ~Z() noexcept(sizeof(f(T{}, 0)) == 1) { } };\nstruct M7 { ~M7() { } };\n'
AT='sizeof(f(T{}, 0)) == 1 ? '
U={
'c1_unused':'int g() { struct L { M7 m; ~L() = default; }; return @; }\n',
'c1_call':'int g() { struct L { M7 m; ~L() = default; }; L* p = nullptr; (void)p; return @; }\n',
'c1_tmpl':'template<class T> int h(T) { struct L { M7 m; ~L() = default; }; return %; }\nint g() { return h(1); }\n',
'c1_tmpl_member':'template<class T> struct K { static int go() { struct L { Z<T> m; ~L() = default; }; return %; } };\nint g() { return K<int>::go(); }\n',
'c1_lambda':'int g() { return [] { struct L { M7 m; ~L() = default; }; return @; }(); }\n',
'c1_nested':'int g() { struct O { struct L { M7 m; ~L() = default; }; int go() { return @; } }; return O{}.go(); }\n',
'c1_new':'int g() { struct L { M7 m; L() { } ~L() = default; }; return new L ? @ : 0; }\n',
'c1_trait':'int g() { struct L { Z<!> z; ~L() = default; }; return __is_nothrow_destructible(L) ? 7 : 50; }\n',
'c1_trait_t':'template<class T> int h(T) { struct L { Z<T> z; ~L() = default; }; return __is_nothrow_destructible(L) ? 7 : 50; }\nint g() { return h(!{}); }\n',
'c1_trait_in':'template<bool B> struct C { static int go() { return B ? 7 : 50; } };\nint g() { struct L { Z<!> z; ~L() = default; }; return C<__is_nothrow_destructible(L)>::go(); }\n',
'c1_trait_base':'int g() { struct B { Z<!> z; }; struct L : B { ~L() = default; }; return __is_nothrow_destructible(L) ? 7 : 50; }\n',
'c1_virtual':'int g() { struct B { virtual int go() { return 1; } virtual ~B() noexcept(false) { } }; struct L : B { Z<!> z; int go() override { return @; } ~L() = default; }; B* b = new L; return b->go(); }\n',
'c1_noexcept':'int g() { struct L { Z<!> z; ~L() = default; }; L* p = nullptr; return noexcept(p->~L()) ? 7 : 50; }\n',
'c1_delete':'int g() { struct L { Z<!> z; ~L() = default; }; L* p = nullptr; return noexcept(delete p) ? 7 : 50; }\n',
'c1_ctor':'int g() { struct L { Z<!> z; L() noexcept { } ~L() = default; }; return noexcept(L()) ? 7 : 50; }\n',
'c2_body':'template<class T> [[nodiscard]] int h(T) { return 0; }\ntemplate<> int h<int>(int) { return @; }\nint g() { return h(1); }\n',
'c2_inline':'template<class T> __attribute__((always_inline)) inline int h(T) { return 0; }\ntemplate<> inline int h<int>(int) { return @; }\nint g() { return h(1); }\n',
'c2_member':'struct K { template<class T> [[nodiscard]] static int h(T) { return 0; } };\ntemplate<> int K::h<int>(int) { return @; }\nint g() { return K::h(1); }\n',
'c2_operand':'template<class T> __attribute__((aligned('+AT+'16 : 4096))) int h(T) { return 0; }\ntemplate<> int h<!>(!) { return 1; }\nint g() { return (unsigned long)(int (*)(!))h<!> % 4096 ? 7 : 50; }\n',
'c2_param':'template<class T> int h(T* p __attribute__((nonnull))) { return 0; }\ntemplate<> int h<int>(int* p) { return p ? @ : 0; }\nint g() { int x = 0; return h(&x); }\n',
'c2_redecl':'template<class T> [[nodiscard]] int h(T);\ntemplate<> int h<int>(int);\ntemplate<> int h<int>(int) { return @; }\nint g() { return h(1); }\n',
}
for n,u in U.items():
    u=Z+u if n.startswith('c1') else u
    v=H+u.replace('!','E').replace('@','('+S+')' if S[0]!='(' else S).replace('%{',D+'{').replace('return %',"return "+D)+M
    P[n]=(R,{'a.cpp':v}); P[n+'.r']=(R,{'a.cpp':v.replace('int f(const msys::E&, int);','int k(const msys::E&, int);')})
