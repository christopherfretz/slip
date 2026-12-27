"""A check that fails without a failed lookup, and `hit(t)` written behind the failure."""
import stop
D=stop.D+'''template <class T> requires (sizeof(T) == 77) constexpr int cv = 1;
template <class T> requires (sizeof(T) == 77) struct Cls { Cls(...); int m; static constexpr int s = 1; };
template <class T> requires (sizeof(T) == 77) using Al = T;
template <class T> requires (sizeof(T) == 77) int cf(...);
template <Is77 T> int cg(...);
template <int N> requires (N == 77) struct CN { static constexpr int s = 1; };
template <class T, class U> concept Tr = true;
template <int N> struct Pos { static_assert(true); };
template <bool B> struct EI { }; template <> struct EI<true> { using type = int; static constexpr int s = 1; };
'''
H='hit(t)'; F={
'cast-ptr':'static_cast<int *>(sizeof(T))','cast-ref':'static_cast<T &>(sizeof(T))','cast-const':'const_cast<int *>(sizeof(T) + 1)','cast-dyn':'dynamic_cast<int *>(&t)','cast-re':'reinterpret_cast<T>(sizeof(T))','ccast':'(T)(sizeof(T))','deref':'*sizeof(T)','addr-rv':'&sizeof(T)','assign-rv':'(sizeof(T) = 3)','call-int':'sizeof(T)(1)','neg-arr':'sizeof(int[sizeof(T) == 77 ? 1 : -1])','zero-arr-ref':'sizeof(int[int(sizeof(T)) - 100])','ref-void':'sizeof(decltype(static_cast<void>(sizeof(T))) &)','void-arg':'fv(static_cast<void>(sizeof(T)))','init-many':'int{sizeof(T), 2}','narrow':'char{sizeof(T) + 1000}','shift':'(1 << nullptr_t_v<T>)','cv':'cv<T>','cls-s':'Cls<T>::s','cls-obj':'Cls<T>{1}','alias':'Al<T>{}','cf':'cf<T>(1)','cg':'cg<T>(1)','cn':'CN<sizeof(T)>::s','narrow-targ':'sizeof(Pos<sizeof(T) - 1000ull>)','ternary-mix':'(true ? t : 1)','ptr-plus':'(&t + &t)','mem-int':'sizeof(T).m','subscript':'sizeof(T)[1]','throw':'(sizeof(T) + (throw 1))','lambda':'[](auto x) requires (sizeof(x) == 77) { return 1; }(t)','typeid':'(+t)','delete':'delete sizeof(T)','new-abstract':'new T&','noexcept-v':'EI<noexcept(fx() + sizeof(T))>::s'}
F.pop('shift')
W={'plus':'%s + '+H+';','comma':'(%s, '+H+');','arg2':'fv(%s, '+H+');','brace2':'Any{%s, '+H+'};','eq':'%s == '+H+';','cond':'%s ? '+H+' : 0;','cast-op':'static_cast<decltype(%s)>('+H+');','dt':'typename Ty<decltype(%s, '+H+')>;'}
C={}
for a,f in F.items():
    for b,w in W.items(): C[f'{a}/{b}']='requires (T t) { %s }'%(w%f)
R={'noexcept/later':'{ fx() } noexcept; hit(t);','noexcept/ret':'{ fx() } noexcept -> Tr<decltype(hit(t))>;','noexcept/ret-args':'{ fx() } noexcept -> Tr<decltype(fv(hit(t)))>;','noexcept/self':'{ fv(sizeof(T)) } noexcept -> Tr<decltype(hit(t))>;','ret/arg':'{ t.v } -> Two77<decltype(hit(t))>;','ret-false/later':'{ sizeof(T) } -> Is77; hit(t);','nested/later':'requires (sizeof(T) == 77); hit(t);','nested/and':'requires (sizeof(T) == 77) && Tr<T, decltype(hit(t))>;','nested/and-expr':'requires (sizeof(T) == 77 && sizeof(hit(t)) == 4);','nested/comma':'requires (sizeof(hit2(t)) == 4, sizeof(T) == 77);','nested/tern':'requires (sizeof(T) == 77 ? sizeof(hit(t)) == 4 : false);','nested/concept-arg':'requires Two77<T, decltype(hit(t))>;','nested/concept-false-first':'requires Is77<T> && Two77<T, decltype(hit(t))>;','type/class':'typename Cls<T>; hit(t);','type/two':'typename Tys<Cls<T>, decltype(hit(t))>;','type/two-al':'typename Tys<Al<T>, decltype(hit(t))>;','type/alias':'typename Al<T>; hit(t);','type/cls-arg':'typename Cls<Ty<decltype(hit(t))>>;'}
R.pop('nested/comma')
for a,r in R.items(): C[a]='requires (T t) { %s }'%r
A={'atom/plus':'(cv<T> + sizeof(hit(T{})) == 77)','atom/cls':'(Cls<T>::s + sizeof(hit(T{})) == 77)','atom/cast':'(bool)(static_cast<int *>(sizeof(T)) == hit(T{}))','atom/cond':'(sizeof(T) == 77 ? sizeof(hit(T{})) == 4 : false)','atom/concept-arg':'Two77<T, decltype(hit(T{}))>','atom/and-paren':'((sizeof(T) == 77) && sizeof(hit(T{})) == 4)','atom/bool-and':'(bool)(sizeof(T) == 77 && sizeof(hit(T{})) == 4)','atom/mul':'(sizeof(T) * 0 * sizeof(hit(T{})) == 1)','atom/noexcept':'(noexcept(fx()) && noexcept(hit(T{})))'}
C|=A
P={}
for o,(d,e) in stop.OBS.items():
    for n,c in C.items():
        P[f'{o}/{n}']=(d+'namespace acme { int hit(const K<int> &); }\n'+D+f'template <class T> concept C = {c};\n','namespace legacy { struct E { int v; }; }\nstatic_assert(!C<legacy::E>);\n'+e.replace('int z = sizeof(K<int>);\n',''))
