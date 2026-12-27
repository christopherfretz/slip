"""Twins: before and after differ in which candidates an unsatisfied check met; the check stays unsatisfied. D = read-only dep (same on both sides), M = file, legacy -> acme."""
P={}
EI='template <bool B, class T = void> struct eif { }; template <class T> struct eif<true, T> { using type = T; };\ntemplate <class, class U> struct snd { using type = U; };\n'
CH='template <class T> concept C = requires (T t) { hit(t); };\n'
def adl(n,mach,cand,rest,old='inline int hit(int*) { return 1; }'):   # the concept is the library's, the type moves, ADL meets the destination's candidate
    P['adl_'+n]=(EI+mach+CH+'namespace legacy { %s }\nnamespace acme { %s }\n'%(old,cand),'namespace legacy { struct E { int v; }; }\n'+rest)
def own(n,mach,cand,rest,old='inline int hit(int*) { return 1; }'):   # the concept moves too: its definition-time set changes
    P['own_'+n]=(EI+mach+'namespace legacy { %s }\nnamespace acme { %s }\n'%(old,cand),'namespace legacy { struct E { int v; }; '+CH.strip()+' }\n'+rest.replace('C<','legacy::C<'))
def both(*a,**k): adl(*a,**k); own(*a,**k)
E='legacy::E'
# 0 control: nothing instantiated
both('ctl','','template <class T> typename eif<sizeof(T) == 99>::type hit(T) { }','int main() { return C<legacy::E> ? 50 : 7; }\n')
both('ctl_none','','inline int hit(int*, int) { return 1; }','int main() { return C<legacy::E> ? 50 : 7; }\n')
both('deleted','struct Any { template <class T> Any(T) { } };\n','void hit(Any) = delete;','int main() { return C<legacy::E> ? 50 : 7; }\n')
both('ambig','struct Any { template <class T> Any(T) { } }; struct Any2 { template <class T> Any2(T) { } };\n','void hit(Any); void hit(Any2);','int main() { return C<legacy::E> ? 50 : 7; }\n')
# 1 friend injection, seen by constant evaluation
TAG='struct Tag { friend constexpr int flag(Tag); };\ntemplate <class T> struct Inj { friend constexpr int flag(Tag) { return 1; } };\n'
INJ='template <class T> typename eif<sizeof(Inj<T>) == 99>::type hit(T) { }'
PRE='static_assert(!C<legacy::E>);\n'
both('inj_req',TAG,INJ,PRE+'template <class T> int g() { if constexpr (requires { typename eif<(flag(T{}), true)>::type; }) return 50; else return 7; }\nint main() { return g<Tag>(); }\n')
both('inj_bcp',TAG,INJ,PRE+'int main() { return __builtin_constant_p(flag(Tag{})) ? 50 : 7; }\n')
both('inj_bcp_t',TAG,INJ,PRE+'template <class T> int g() { return __builtin_constant_p(flag(T{})) ? 50 : 7; }\nint main() { return g<Tag>(); }\n')
both('inj_over',TAG,INJ,PRE+'template <class T, int = flag(T{})> int p(int) { return 50; }\ntemplate <class T> int p(...) { return 7; }\nint main() { return p<Tag>(0); }\n')
# 2 completeness: a class instantiated by the check while its argument is incomplete
CMP='template <class T, class = void> struct Is { static constexpr int v = 7; };\ntemplate <class T> struct Is<T, decltype(void(sizeof(T)))> { static constexpr int v = 50; };\nstruct F;\n'
both('complete',CMP,'template <class T> typename eif<Is<typename snd<T, F>::type>::v == 99>::type hit(T) { }',PRE+'struct F { };\nint main() { return Is<F>::v; }\n')
CM2='template <class T> struct Sz { static constexpr int v = requires { sizeof(T); } ? 7 : 50; };\nstruct F;\n'
both('complete_req',CM2,'template <class T> typename eif<Sz<typename snd<T, F>::type>::v == 99>::type hit(T) { }',PRE+'struct F { };\nint main() { return Sz<F>::v; }\n')
OV='template <class T> struct Ov { static constexpr int v = sizeof(ov(T{})) == 1 ? 7 : 50; };\nstruct G { }; char (&ov(...))[2];\n'
both('poi_adl',OV,'template <class T> typename eif<Ov<typename snd<T, G>::type>::v == 99>::type hit(T) { }',PRE+'char ov(G);\nint main() { return Ov<G>::v; }\n')
# 3 a static member with a side effect, instantiated by the check
REG='inline int n = 7;\ntemplate <class T> struct Reg { static const int v; };\ntemplate <class T> const int Reg<T>::v = (n = 50);\n'
both('reg_direct',REG,'template <class T> typename eif<Reg<T>::v == 3>::type hit(T) { }',PRE+'int main() { return n; }\n')
FN='template <class T> constexpr int f(bool b) { if (b) return *&Reg<T>::v; return 1; }\n'
both('reg_fn',REG+FN,'template <class T> typename eif<f<T>(false) == 2>::type hit(T) { }',PRE+'int main() { return n; }\n')
both('reg_fn_int',REG+FN,'template <class T> typename eif<f<typename snd<T, int>::type>(false) == 2>::type hit(T) { }',PRE+'int main() { return n; }\n')
both('reg_auto',REG+'template <class T> auto fa() { return Reg<T>::v + *&Reg<T>::v; }\n','template <class T> typename eif<sizeof(fa<T>()) == 2>::type hit(T) { }',PRE+'int main() { return n; }\n')
both('reg_auto_int',REG+'template <class T> auto fa() { return *&Reg<T>::v; }\n','template <class T> typename eif<sizeof(fa<typename snd<T, int>::type>()) == 2>::type hit(T) { }',PRE+'int main() { return n; }\n')
both('reg_inline','inline int n = 7;\ntemplate <class T> struct Reg { static inline const int v = (n = 50); };\n'+FN,'template <class T> typename eif<f<T>(false) == 2>::type hit(T) { }',PRE+'int main() { return n; }\n')
VT='inline int n = 7;\ntemplate <class T> const int rv = (n = 50);\ntemplate <class T> constexpr int f(bool b) { if (b) return *&rv<T>; return 1; }\n'
both('reg_var',VT,'template <class T> typename eif<f<T>(false) == 2>::type hit(T) { }',PRE+'int main() { return n; }\n')
both('reg_noexc',REG+'template <class T> void ne() noexcept(noexcept(*&Reg<T>::v)) { }\n'+FN,'template <class T> typename eif<noexcept(ne<T>()) && f<T>(false) == 2>::type hit(T) { }',PRE+'int main() { return n; }\n')
# 4 the same without a type of the user: a function of the user holds the check
both('reg_if',REG+FN,'template <class T> typename eif<f<T>(false) == 2>::type hit(T) { }','template <class T> int g(T) { if constexpr (C<T>) return 50; else return n; }\nint main() { return g(legacy::E{}); }\n')
# 5 order: the check fails at another name
both('order',REG+FN+'','template <class T> typename eif<f<T>(false) == 2>::type hit(T) { } ','template <class T> concept Two = requires (T t) { typename T::nope; } || requires (T t) { hit(t); };\nint main() { return Two<legacy::E> ? 50 : n; }\n')
