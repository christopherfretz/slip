"""inner5.py: wrong twins (and right ones) aimed at a rule about the failed lookup of a check: other ways to reject `hit`, other lookups with an equal number (`swap`: a candidate of `legacy` is left behind and one of `acme` is met), two failed names, a check whose own account is 0 and whose nested check holds the charge, a charge by a default argument, a member candidate, a name found beside."""
import inner
NE='template <class T> constexpr bool empty() { return __is_empty(T); }\ntemplate <class T> struct Em { static constexpr bool value = empty<T>(); };\n'
K0='template <class T> struct K0 { char c[1]; };\n'
N='typename K<dep_t<T, int>>::nope'
# how the candidate `NAME` is rejected; each instantiates KK<int>
R={'conv':'int NAME(const KK<int>&);','val':'int NAME(KK<int>);',
'sfinae':'template <class T, int = sizeof(typename KK<dep_t<T, int>>::nope)> int NAME(const T&);',
'constr':'template <class T> requires (sizeof(KK<dep_t<T, int>>) == 77) int NAME(const T&);',
'conc':'template <class T> concept Z_NAME = sizeof(KK<dep_t<T, int>>) == 77; template <Z_NAME T> int NAME(const T&);',
'ret':'template <class T> typename KK<dep_t<T, int>>::nope NAME(const T&);',
'ctor':'struct X_NAME { template <class T, int = sizeof(typename KK<dep_t<T, int>>::nope)> X_NAME(const T&); }; int NAME(X_NAME);',
'arity':'int NAME(const KK<int>&, int);'}
def cand(r,name,kk): return R[r].replace('NAME',name).replace('KK',kk)
NO='!requires (T t) { hit(t); }'
# expression, what stands before the check, is a candidate left behind in legacy
E={'one':(NO,'',''),
'pre':('!Em<T>::value && '+NO,NE,''),
'post':(NO+' && !Em<T>::value',NE,''),
'swap':(NO,'','hit'),
'two':(NO+' && !requires (T t) { hat(t); }','','hat'),
'and':('!(requires (T t) { hit(t); } && requires (T t) { hat(t); }) || (sizeof(T) > 0)','','hat'),
'nestswap':('In<T> && !requires (T t) { nope(t); }','template <class T> concept In = !requires (T t) { hit(t); };\n','hit'),
'nestpre':('In<T> && !requires (T t) { nope(t); }',NE+'template <class T> concept In = !Em<T>::value && !requires (T t) { hit(t); };\n',''),
'nestfound':('In<T> && !requires (T t) { nope(t); }',inner.BX+'template <class T> concept In = requires (T t) { hit(t); };\n','hit'),
'nestV':('In<T> && !requires (T t) { nope(t); }',inner.BX+'template <class T> constexpr bool V = requires (T t) { hit(t); };\ntemplate <class T> concept In = V<T>;\n',''),
'reqin':('requires { requires In<T>; } && !requires (T t) { nope(t); }',inner.BX+'template <class T> concept In = requires (T t) { hit(t); };\n','hit'),
'dta':('sizeof(D<T>) == 4 && !requires (T t) { nope(t); }',NE+'template <class T, bool B = !Em<T>::value && !requires (T t) { hit(t); }> struct D { int x; };\n',''),
'dtaswap':('sizeof(D<T>) == 4 && !requires (T t) { nope(t); }','template <class T, bool B = !requires (T t) { hit(t); }> struct D { int x; };\n','hit'),
'foundone':('sizeof(hit(dv<T>())) == 4 && !requires (T t) { nope(t); }',inner.BX,'hit'),
'V':('V<T> && !requires (T t) { nope(t); }',inner.BX+'template <class T> constexpr bool V = requires (T t) { hit(t); };\n',''),
'fx':('fv<T> == 4 && !requires (T t) { nope(t); }','FX',''),
'member':('!requires (T t) { hit(t).foo; }',inner.BX,''),
'oper':('!requires (T t) { t + 1; }','','')}
P={}
for en,(e,b,left) in E.items():
    for r in R:
        if en not in('one','pre','swap','nestswap') and r not in('conv','sfinae'): continue
        if en=='nestfound' or en=='foundone' or en=='reqin' or en=='V' or en=='nestV':
            if r!='conv' : continue
        for s,(bb,m) in inner.S.items():
            if s=='vt' and r!='conv': continue
            for w,v in(('wrong','50'),('right','7')):
                nm='operator+' if en=='oper' else 'hit'
                if en=='oper' and r!='conv': continue
                c='int operator+(const K<int>&, int);' if en=='oper' else cand(r,nm,'K')
                lg=cand(r,left,'K0') if left else ''
                before=b; own=''
                if b=='FX': before=''; own='constexpr int fx() { return sizeof(hit(legacy::E{})); }\ntemplate <class T> constexpr int fv = fx();\ntemplate <class T> concept C = %s;\n'%e
                dep=inner.H+bb.replace('@',v)+K0+(inner.BX if b=='FX' else '')+before+('' if own else f'template <class T> concept C = {e};\n')+f'namespace legacy {{ {lg} }}\nnamespace acme {{ {c} }}\n'
                P[f'{en}-{r}-{s}-{w}']=(dep,'namespace legacy { struct E { int v; }; }\n'+own+'static_assert(C<legacy::E>);\n'+m)
if __name__=='__main__': print(len(P))
