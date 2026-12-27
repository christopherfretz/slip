P={}
W='#pragma once\nnamespace other { struct W {}; }\n'
TR='#pragma once\n#include "w.h"\nnamespace acme {\ntemplate <class T, class = void> struct has { static constexpr int v = 5; };\ntemplate <class T> struct has<T, decltype(void(T() % 1))> { static constexpr int v = 11; };\n}\n'
OWN='#pragma once\n#include "dep/w.h"\nnamespace legacy {\nstruct K { int k = 0; };\ninline int operator%(other::W, int) { return 11; }\n}\n#include "dep/t.h"\n'
base={'dep/w.h':W,'dep/t.h':TR,'own.h':OWN}
P['trait']={**base,'plain.cpp':'#include "own.h"\nint uses();\nint main() { return uses() + legacy::K().k; }\n','uses.cpp':'#include "own.h"\nint uses() { return acme::has<other::W>::v; }\n'}
# the changed row in code that nobody compiles
for n,f in (('inline','inline int never() { return acme::has<other::W>::v; }'),('template','template <class T> int never(T) { return acme::has<other::W>::v; }'),
            ('plainfn','int never() { return acme::has<other::W>::v; }'),('staticfn','static int never() { return acme::has<other::W>::v; }'),
            ('var','constexpr int never = acme::has<other::W>::v;'),('cls','template <class T> struct C { static constexpr int n = acme::has<other::W>::v; };\nint c = sizeof(C<int>);'),
            ('clsuse','template <class T> struct C { static constexpr int n = acme::has<other::W>::v; };\nint c() { return C<int>::n; }')):
    P['never_'+n]={**base,'m.cpp':f'#include "own.h"\n{f}\nint main() {{ return legacy::K().k + 7; }}\n'}
# right: another candidate of the destination, the same end
D='''#pragma once
#include "w.h"
namespace acme {
struct Out {};
template <class T, class = decltype(T() + 1)> inline int put(Out, T) { return 3; }
}
'''
O2='''#pragma once
#include "dep/w.h"
#include "dep/t.h"
namespace other { struct Os {}; template <class T> inline int put(Os, const T &) { return 7; } }
namespace legacy { struct K { int k = 0; }; }
template <class T, class = void> struct can { static constexpr int v = 5; };
template <class T> struct can<T, decltype(void(put(other::Os(), T())))> { static constexpr int v = 11; };
'''
b2={'dep/w.h':W,'dep/t.h':D,'own.h':O2}
P['cand']={**b2,'m.cpp':'#include "own.h"\nint use() { return can<legacy::K>::v; }\nint main() { return use() + legacy::K().k; }\n'}
P['cand_inline']={**b2,'m.cpp':'#include "own.h"\ninline int use() { return can<legacy::K>::v; }\nint main() { return 7 + legacy::K().k; }\n'}
P['cand_two']={**b2,'own.h':O2+'inline int use() { return can<legacy::K>::v; }\n','a.cpp':'#include "own.h"\nint a() { return legacy::K().k; }\n','m.cpp':'#include "own.h"\nint a();\nint main() { return a() + use(); }\n'}
P['cand_fn']={**b2,'m.cpp':'#include "own.h"\ntemplate <class T> int go(T t) { return put(other::Os(), t); }\nint main() { return go(legacy::K()) + legacy::K().k; }\n'}
# hash_value twin and a direct difference beside a released row
P['direct']={'dep/w.h':W,'dep/t.h':D+'namespace acme { inline int f(long) { return 1; } inline int g(int) { return 1; } }\n','own.h':O2+'namespace legacy { inline int f(long) { return 2; } }\n','m.cpp':'#include "own.h"\nint use() { return can<legacy::K>::v; }\nint main() { return use() + legacy::K().k; }\n'}
# failed attempts
TAKES='template <class T> inline int probe(const T &) { return 1; }'; OTHER='template <class T> inline int probe(const T &, int) { return 1; }'
dep=lambda x:'#pragma once\nnamespace acme { struct Taken { int v = 1; }; '+x+' }\n'
LOC='#pragma once\nnamespace legacy { struct Loc { int v = 3; }; }\n'
T='''#include "dep/dep.h"
#include "loc.h"
template <class T, class = void> struct S { int same() { return 1; } static const int v = 0; template <class U> static int g(U) { return S<U>::v; } friend int adl(S &) { return 0; } };
template <class T> struct S<T, decltype((void)probe(T()))> { int same() { return 1; } static const int v = 7; template <class U> static int g(U) { return S<U>::v; } friend int adl(S &) { return 7; } };
'''
F='int f1() { return sizeof(S<legacy::Loc>); }\n'; A='int f2(S<legacy::Loc> &t) { return adl(t); }\n'; U='int u(S<legacy::Loc> &s) { return s.same(); }\n'
Q={'expl_value':(TAKES,T+F+'template struct S<legacy::Loc>;\nint main() { return S<legacy::Loc>::v; }\n'),
'adl_value':(TAKES,T+'S<legacy::Loc> s;\n'+F+A+'int main() { return f2(s); }\n'),
'member_value':(TAKES,T+F+'int main() { return S<int>::g(legacy::Loc()); }\n'),
'expl_size':(TAKES,T+F+'template struct S<legacy::Loc>;\nint main() { return f1() - 1; }\n'),
'fails_in_both':(OTHER,T+'S<legacy::Loc> s;\n'+F+A+'template struct S<legacy::Loc>;\nint main() { return f2(s); }\n')}
Q|={n+'_unmarked':(p,m.replace(T,T+U)) for n,(p,m) in list(Q.items())}
Q|={n:(p,T+U+m) for n,p,m in (('only_member_expl',TAKES,'template struct S<legacy::Loc>;\nint main() { return S<legacy::Loc>::v; }\n'),
('only_member_adl',TAKES,A+'int main() { S<int> *p = nullptr; (void)p; extern S<legacy::Loc> s; return f2(s); }\nS<legacy::Loc> s;\n'),
('only_member_fails_in_both',OTHER,'template struct S<legacy::Loc>;\nint main() { return 0; }\n'),
('only_member_fails_in_both_adl',OTHER,A+'int main() { return 0; }\n'))}
for n,(p,m) in Q.items(): P[n]={'dep/dep.h':dep(p),'loc.h':LOC,'m.cpp':m}
P['cand_two']={**b2,'own.h':O2+'inline int use() { return can<legacy::K>::v; }\n','a.cpp':'#include "own.h"\nint a() { return sizeof(legacy::K) - 4 + legacy::K().k; }\nvoid a(legacy::K) {}\n','m.cpp':'#include "own.h"\nint a();\nint main() { return a() + use(); }\nvoid m(legacy::K) {}\n'}
P['both']={'dep/w.h':W,'dep/t.h':D+TR.split('"w.h"\n')[1],'own.h':O2+'namespace legacy { inline int operator%(other::W, int) { return 11; } }\n','m.cpp':'#include "own.h"\nint use() { return can<legacy::K>::v; }\nint two() { return acme::has<other::W>::v; }\nint main() { return use() + two() + legacy::K().k; }\n'}
WO='#pragma once\nnamespace other { struct W {}; struct Os {}; template <class T> inline int put(Os, const T &) { return 7; } }\n'
DW='#pragma once\n#include "w.h"\nnamespace acme {\ntemplate <class T> inline int put(other::Os, const T &) { return 3; }\n}\n'
OW=O2.replace('namespace other { struct Os {}; template <class T> inline int put(Os, const T &) { return 7; } }\n','')
USES={'fn':'int use() { return can<legacy::K>::v; }','inline':'inline int use() { return can<legacy::K>::v; }','cls':'template <class T> struct C { char a[can<T>::v]; };\nint use() { return sizeof(C<legacy::K>); }',
'var':'constexpr int u = can<legacy::K>::v;\nint use() { return u; }','tpl':'template <class T> int un() { return can<legacy::K>::v; }\nint use() { return 11; }','member':'template <class T> struct C { static constexpr int n = can<T>::v; };\nint use() { return C<legacy::K>::n; }',
'static':'static int never() { return can<legacy::K>::v; }\nint use() { return 11; }','lambda':'int use() { return [] { return can<legacy::K>::v; }(); }'}
for n,u in USES.items():
    m='#include "own.h"\n'+u+'\nint main() { return use() + legacy::K().k; }\nvoid m(legacy::K) {}\n'
    if n=='inline': m=m.replace('return use()','return 11')
    P['r_'+n]={**b2,'m.cpp':m}
    P['w_'+n]={'dep/w.h':WO,'dep/t.h':DW,'own.h':OW,'m.cpp':m}
FULL='''#pragma once
namespace acme {
struct Code { int c; constexpr Code(int v) : c(v) {} };
struct Raw { int r = 5; constexpr operator Code() const { return Code(r); } };
constexpr int hash_value(const Code &) { return 1; }
constexpr int hash_value(const char *) { return 4; }
%s
}
'''
HU='using ::acme::hash_value;'
HO='#pragma once\n#include "dep/h.h"\nnamespace legacy {\nstruct Token { int t; };\n%s\n}\n'
HR='constexpr int hash_value(const Token &) { return 2; }'; HS=HR+'\ntemplate <class T> constexpr int hash_value(const T &) { return 2; }'
HM='#include "own.h"\nint main() { int k = acme::combine(acme::Code(3)) * 100 + acme::combine(acme::Raw{}) * 10; legacy::Token t{7}; return k + acme::combine(t); }\n'
HB={'plain':'%s return hash_value(v);','lambda':'%s return [&] { return hash_value(v); }();','generic_lambda':'%s return [](const auto &x) { return hash_value(x); }(v);',
'local_class':'%s struct L { static int f(const T &x) { return hash_value(x); } }; return L::f(v);','local_member':'%s struct L { static int f(const T &x) { return hash_value(x); } int g(const T &x) { return f(x); } }; return L().g(v);'}
for n,b in HB.items():
    for k,u in (('adl',''),('using',HU)):
        for w,o in (('right',HR),('wrong',HS)):
            P[f'h_{n}_{k}_{w}']={'dep/h.h':FULL%('template <class T> int combine(const T &v) { '+b%u+' }'),'own.h':HO%o,'m.cpp':HM}
P['same_block']={**P['both'],'own.h':O2.replace('struct K { int k = 0; };','struct K { int k = 0; }; inline int operator%(other::W, int) { return 11; }')}
# 25 Dec: the rulings' missing forms. n_<form>_<r|w>
CAN2='#pragma once\n#include "dep/t.h"\nnamespace legacy { struct K { int k = 0; }; }\n'
TV='template <class T, class = void> struct can { static constexpr int v = 5; };\ntemplate <class T> struct can<T, decltype(void(put(other::Os(), T())))> { static constexpr int v = 11; };\n'
NW='#pragma once\nnamespace other {\nstruct W { };\nstruct Os { };\ntemplate <class T> int put(Os, const T &) { return 7; }\n}\n'
ND={'r':'struct Out { };\ntemplate <class T, class = decltype(T() + 1)> int put(Out, T) { return 3; }\n','w':'template <class T> int put(other::Os, const T &) { return 3; }\n'}
SELF='template <class T, class = void> struct can { static constexpr int v = 5; static int own() { return can<T>::v; } };\ntemplate <class T> struct can<T, decltype(void(put(other::Os(), T())))> { static constexpr int v = 11; static int own() { return can<T>::v; } };\n'
CON='template <class T> concept puts = requires(T t) { put(other::Os(), t); };\ntemplate <class T> struct can { static constexpr int v = 5; };\ntemplate <class T> requires puts<T> struct can<T> { static constexpr int v = 11; };\n'
CON2='template <class T> concept puts = requires(T t) { put(other::Os(), t); };\ntemplate <class T> constexpr int ask() { if constexpr (puts<T>) return 11; else return 5; }\n'
NF={'cached':(TV,'int first() { return sizeof(can<legacy::K>); }\nint second() { return can<legacy::K>::v; }','second()'),
'cachedinl':(TV,'inline int first() { return can<legacy::K>::v; }\nint second() { return can<legacy::K>::v; }','second()'),
'cls':(TV,'template <class T> struct C { char a[can<T>::v]; };','sizeof(C<legacy::K>)'),
'self':(SELF,'int size() { return sizeof(can<legacy::K>); }','can<legacy::K>::own()'),
'conspec':(CON,'int use() { return can<legacy::K>::v; }','use()'),
'confn':(CON2,'int use() { return ask<legacy::K>(); }','use()')}
for n,(tr,u,v) in NF.items():
    for w in 'rw':
        P[f'n_{n}_{w}']={'dep/w.h':NW,'dep/t.h':'#pragma once\n#include "w.h"\nnamespace acme {\n'+ND[w]+'}\n','own.h':CAN2+tr,'m.cpp':f'#include "own.h"\n{u}\nvoid named(legacy::K) {{ }}\nint main() {{ return {v} + legacy::K().k; }}\n'}
# an operator of the destination that is considered and dropped: enum flags, a printer
BD='''#pragma once
namespace acme {
template <bool B, class T = void> struct on_if { };
template <class T> struct on_if<true, T> { using type = T; };
template <class E> struct is_flags { static constexpr bool value = %s; };
template <class E, class = typename on_if<is_flags<E>::value>::type> constexpr E operator|(E a, E b) { return E(int(a) | int(b) | 16); }
}
'''
BO='#pragma once\n#include "dep/t.h"\nnamespace legacy {\nenum class F { a = 1, b = 2 };\n%s\n}\ntemplate <class T> int both(T a, T b) { return int(a | b); }\n'
BM='#include "own.h"\nvoid named(legacy::F) { }\nint main() { return both(legacy::F::a, legacy::F::b); }\n'
P['n_flags_r']={'dep/t.h':BD%'false','own.h':BO%'constexpr F operator|(F a, F b) { return F(int(a) | int(b)); }','m.cpp':BM}
P['n_flags_w']={'dep/t.h':BD%'__is_enum(E)','own.h':BO%'constexpr F operator|(F a, long b) { return a; }\ntemplate <class X, class Y> constexpr F operator|(X a, Y b) { return F(int(a) | int(b)); }','m.cpp':BM}
PD='#pragma once\nnamespace other { struct Os { int n = 0; }; }\nnamespace acme {\nstruct Err { };\n%s\n}\n'
PO='''#pragma once
#include "dep/t.h"
namespace legacy {
struct K { int k = 0; };
inline other::Os &operator<<(other::Os &o, const K &) { o.n += 11; return o; }
}
template <class T, class = void> struct prints { static constexpr bool v = false; };
template <class T> T &&make();
template <class T> struct prints<T, decltype(void(make<other::Os &>() << make<const T &>()))> { static constexpr bool v = true; };
template <class T> int print(const T &t) { other::Os o; if constexpr (prints<T>::v) o << t; else o.n = 5; return o.n; }
'''
PM='#include "own.h"\nvoid named(legacy::K) { }\nint main() { return print(legacy::K()); }\n'
P['n_printer_r']={'dep/t.h':PD%'template <class S, class T, class = decltype(T().message())> S &operator<<(S &s, const T &) { s.n += 100; return s; }','own.h':PO,'m.cpp':PM}
P['n_printer_w']={'dep/t.h':PD%'template <class T> other::Os &operator<<(other::Os &s, const T &) { s.n += 100; return s; }','own.h':PO.replace('const K &)','const K &, ...)').replace('inline other::Os &operator<<(other::Os &o, const K &, ...) { o.n += 11; return o; }','') ,'m.cpp':PM}
P['n_binding_r']={**P['n_cached_r'],'m.cpp':'#include "own.h"\nnamespace legacy { struct Two { int a = 4, b = 7; }; }\nauto [x, y] = legacy::Two();\nint use() { return can<legacy::K>::v; }\nvoid named(legacy::K) { }\nint main() { return use() - x - y; }\n'}
P['n_binding_ns']={**P['n_cached_r'],'m.cpp':'#include "own.h"\nnamespace legacy { struct Two { int a = 4, b = 7; }; auto [x, y] = Two(); }\nint use() { return can<legacy::K>::v; }\nvoid named(legacy::K) { }\nint main() { return use() - legacy::x - legacy::y; }\n'}
P['n_binding_alone']={**P['n_cached_r'],'own.h':CAN2,'m.cpp':'#include "own.h"\nnamespace legacy { struct Two { int a = 4, b = 7; }; auto [x, y] = Two(); }\nvoid named(legacy::K) { }\nint main() { return 11 - legacy::x - legacy::y; }\n'}
PO2=PO.replace('inline other::Os &operator<<(other::Os &o, const K &) { o.n += 11; return o; }','template <class T, class = decltype(T().k)> other::Os &operator<<(other::Os &o, const T &) { return o; }')
PO2=PO2[:PO2.index('template <class T, class = void> struct prints')]+'template <class T, class = void> struct prints { static constexpr int v = 5; };\ntemplate <class T> struct prints<T, decltype(void(make<other::Os &>() << make<const T &>()))> { static constexpr int v = 11; };\ntemplate <class T> int print(const T &) { return prints<T>::v; }\n'
for w,o in (('r','template <class S, class T, class = decltype(T().message())> S &operator<<(S &s, const T &) { return s; }'),('w','template <class T> other::Os &operator<<(other::Os &s, const T &) { return s; }')):
    P['t_printer_'+w]={'dep/w.h':OTHERS_ if False else NW,'dep/t.h':'#pragma once\n#include "w.h"\nnamespace acme {\n'+o+'\n}\n','own.h':PO2.replace('#include "dep/t.h"\n','#include "dep/t.h"\n'),'m.cpp':PM}
# Own declarations with an undecided part (point 1 of the review): each right program, with a hole in its own functions.
import re as _re
_pre='template <class... L> constexpr int one_(L...) { return 1; }\n'
_h1='char a_[([] { struct L { }; return one_(L{}); }())]; (void)a_; '
for _n in list(P):
    _t=P[_n].get('m.cpp','')
    if _n.endswith('_w') or _n.startswith('w_') or 'wrong' in _n or not _t: continue
    _ty='legacy::K' if 'legacy::K' in _t+P[_n].get('own.h','') else 'legacy::Token' if 'legacy::Token' in _t+P[_n].get('own.h','') else None
    for _s,_h in [('ho1',_h1)]+([('ho2',_h1.replace('one_(L{})','one_(L{}, (%s *)nullptr)'%_ty))] if _ty else []):
        _m=_re.sub(r'^((?:inline |static )?int \w+\([^)]*\) \{ )',lambda m:m[1]+_h,_t,flags=_re.M)
        if _m!=_t: P[_s+'_'+_n]={**P[_n],'m.cpp':_m.replace('#include "own.h"\n','#include "own.h"\n'+_pre,1)}
_H='char a_[([] { struct L { }; return %s; }())]; (void)a_; '
_own='#pragma once\n#include "dep/h.h"\nnamespace legacy {\nstruct K { int k = 0; };\ntemplate <class... L> constexpr int one_(L...) { return 1; }\nconstexpr int hv(const K &) { return 2; }\ntemplate <class T> constexpr int hw(const T &) { return 3; }\n%s}\n'
_dep='#pragma once\nnamespace acme {\nstruct Code { int c = 0; };\nconstexpr int hv(const Code &) { return 1; }\ntemplate <class T> constexpr int hw(T *) { return 4; }\n}\n'
def _hp(n,main,own=''): P['hp_'+n]={'dep/h.h':_dep,'own.h':_own%own,'m.cpp':'#include "own.h"\n'+main+'\n'}
_hq=_H%'legacy::one_(L{})'
_hp('qual','inline int use() { '+_hq+'return legacy::hv({}); }\nint main() { return use(); }')
_hp('type','inline int use() { '+_H%'sizeof(legacy::one_(L{}, legacy::K{})) / sizeof(int)'+'return legacy::hv({}); }\nint main() { return use(); }')
_hp('directive','inline int use() { using namespace legacy; '+_H%'one_(L{})'+'return hv(K()) + hw(K()); }\nint main() { return use(); }')
_hp('directive_both','inline int use() { using namespace legacy; using namespace acme; '+_H%'one_(L{})'+'return hv(K()) + hv(Code()) + hw(K()); }\nint main() { return use(); }')
_hp('generic','inline int use() { '+_hq+'auto f = [](const auto &x) { return hv(x) + hw(x); }; return f(legacy::K()); }\nint main() { return use(); }')
_hp('generic_dir','inline int use() { using namespace legacy; '+_H%'one_(L{})'+'auto f = [](const auto &x) { return hv(x) + hw(x); }; return f(K()) + f(acme::Code()); }\nint main() { return use(); }')
_hp('member','int main() { return legacy::S().use(); }','struct S { int use() { '+_H%'one_(L{})'+'return hv(K()) + hw(*this); } };\n')
_hp('member_out','int legacy::S::use() { '+_H%'one_(L{})'+'return hv(K()) + hw(*this); }\nint main() { return legacy::S().use(); }','struct S { int use(); };\n')
_hp('default_arg','inline int use(int n = ([] { struct L { }; return legacy::one_(L{}); }()), legacy::K = {}) { return n; }\nint use(int, legacy::K);\nint main() { return use(); }')
_hp('redeclared','int use(legacy::K = {}); int use(legacy::K);\nint use(legacy::K k) { '+_hq+'return k.k + legacy::hw(k); }\nint main() { return use(); }')
_hp('var','inline int g = [] { '+_hq+'return legacy::hv({}); }();\nint main() { return g; }')
_hp('var_dir','using namespace legacy;\ninline int g = [] { '+_H%'one_(L{})'+'return hv(K()) + hw(K()); }();\nint main() { return g; }')
_hp('using_decl','inline int use() { using legacy::hv; using acme::hv; using legacy::one_; '+_H%'one_(L{})'+'return hv(legacy::K()) + hv(acme::Code()); }\nint main() { return use(); }')
_hp('alias_ns','namespace lg = legacy;\ninline int use() { '+_H%'lg::one_(L{})'+'return lg::hv(lg::K()); }\nint main() { return use(); }')
_hp('func_name','inline int use() { '+_hq+'legacy::K k; return sizeof(__func__) + legacy::hw(k); }\nint main() { return use(); }')
_hp('local_class','inline int use() { '+_hq+'struct Q : legacy::K { int v() { return legacy::hw(*this) + hv(*this); } }; return Q().v(); }\nint main() { return use(); }')
# Holes that make the own declaration itself undecided (kind `indeterminate`): an array with a variable bound, a local
# class with a defaulted destructor, a tag in an attribute.
_own_holes={'oa':'int nb_ = 1; int ab_[nb_]; ab_[0] = 0; (void)ab_; ','ot':'struct A_ { int x; } __attribute__((aligned(sizeof(struct Q_ *)))) d_ = {1}; (void)d_; '}
def _addown():
    for n in list(P):
        t=P[n].get('m.cpp','')
        if n.startswith(('ho','oa_','od_','ot_')) or not t: continue
        for s,h in _own_holes.items():
            put=lambda x: _re.sub(r'^((?:inline |static )?int [\w:]+\([^\n]*?\) \{ )',lambda m:m[1]+h,x,flags=_re.M)
            q={f:(put(x) if f.endswith('.cpp') else x) for f,x in P[n].items()}
            if n.startswith('hp_'): q['own.h']=_re.sub(r'(int use\(\) \{ )',lambda m:m[1]+h,q['own.h'])
            if q!=P[n]: P[s+'_'+n]=q
_addown()
_c='$NOTES/802-files/hosted-4ffc/p/'
for _n in ('alias','later'): P['c_%s_other'%_n]={'dep/dep.h':open(_c+'c-%s-other/dep/dep.h'%_n).read(),'m.cpp':open(_c+'c-%s-other/a.cpp'%_n).read()}
