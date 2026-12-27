"""inner.py: a completed check that reaches a key of each other kind in which `hit(t)` fails (`fail`), is found among others (`found`), or fails in a nested check (`nest`). The value goes 7 -> 50 (wrong) or stays 7 (right: the same instantiations, no effect)."""
H='template <class T, class U> struct dep_s { using type = U; };\ntemplate <class T, class U> using dep_t = typename dep_s<T, U>::type;\ntemplate <class T> T &&dv();\ntemplate <bool B> struct bt { using type = int; static constexpr bool value = true; };\n'
S={'sm':('inline int n = 7;\ntemplate <class T> struct St { static int v; };\ntemplate <class T> int St<T>::v = (n = sizeof(T) == 4 ? @ : 7);\ntemplate <class T> struct K { static constexpr int *p = &St<dep_t<T, long>>::v; char c[p ? 1 : 2]; };\n','int *pa = &St<int>::v; int *pb = &St<long>::v; int z = sizeof(K<int>);\nint main() { return n; }\n'),
'vt':('inline int n = 7;\ntemplate <class T> int vt = (n = sizeof(T) == 4 ? @ : 7);\ntemplate <class T> auto touch() { return &vt<T>; }\ntemplate <class T> struct K { char c[sizeof(touch<dep_t<T, long>>())]; };\n','int *pa = &vt<int>; int *pb = &vt<long>; int z = sizeof(K<int>);\nint main() { return n; }\n')}
BX='template <class T> struct Bx { };\nint hit(...); int hit(const Bx<int>&);\n'
# the expression, true in both images
X={'fail':('','(!requires (T t) { hit(t); })'),
   'found':(BX,'(sizeof(hit(dv<T>())) == 4)'),
   'foundreq':(BX,'(requires (T t) { hit(t); })'),
   'nest':('template <class T> concept In = !(requires (T t) { hit(t); } && T::nope) || (sizeof(T) > 0);\n','(In<T>)')}
I={
'dta':('template <class T, bool B = %s> struct Q { int x; };\n','sizeof(Q<T>) == 4'),
'dtafn':('template <class T, bool B = %s> int q(T);\n','requires (T t) { q(t); }'),
'dtafnd':('template <class T, bool B = %s> auto q(T) { return 1; }\n','requires (T t) { q(t); }'),
'dfa':('template <class T> int q(T, bool b = %s);\n','requires (T t) { q(t); }'),
'dfan':('template <class T> constexpr bool q(bool b = %s) { return b; }\n','q<T>()'),
'alias':('template <class T> using Q = bt<%s>;\n','sizeof(Q<T>) == 1'),
'aliast':('template <class T> using Q = typename bt<%s>::type;\n','sizeof(Q<T>) == 4'),
'nttp':('template <class T, typename bt<%s>::type N = 0> struct Q { int x; };\n','sizeof(Q<T>) == 4'),
'base':('template <class T> struct Q : bt<%s> { };\n','Q<T>::value'),
'partial':('template <class T, bool B> struct Q { char x; };\ntemplate <class T> struct Q<T, %s> { int x; };\n',None),
'partreq':('template <class T> struct Q { char x; };\ntemplate <class T> requires (%s) struct Q<T> { int x; };\n','sizeof(Q<T>) == 4'),
'var':('template <class T> constexpr bool Q = %s;\n','Q<T>'),
'varauto':('template <class T> constexpr auto Q = %s;\n','bool(Q<T>)'),
'smem':('template <class T> struct Q { static constexpr bool v = %s; };\n','Q<T>::v'),
'body':('template <class T> constexpr bool q() { return %s; }\n','q<T>()'),
'bodyif':('template <class T> constexpr bool q() { if constexpr (%s) return true; else return false; }\n','q<T>()'),
'ret':('template <class T> auto q(T) -> bt<%s>;\n','requires (T t) { q(t); }'),
'retauto':('template <class T> auto q(T) { return bt<%s>{}; }\n','requires (T t) { q(t); }'),

'expl':('template <class T> struct Q { explicit(%s) Q(T); };\n','requires (T t) { Q<T>(t); }'),
'reqalias':('template <class T> using Q = bt<%s>;\ntemplate <class T> concept Mid = Q<T>::value;\n','requires { requires Mid<T>; }'),
'reqfn':('template <class T> requires (%s) int q(T);\n','requires (T t) { q(t); }'),
'arr':('template <class T> struct Q { char c[(%s) ? 4 : 5]; };\n','sizeof(Q<T>) == 4'),
'direct':('','%s'),
}
P={}
for i,(d,c) in I.items():
    for x,(pre,e) in X.items():
        if c is None: continue
        dd=d%e if '%s' in d else d; cc=c%e if '%s' in c else c
        for s,(b,m) in S.items():
            for r,v in(('wrong','50'),('right','7')):
                P[f'{i}-{x}-{s}-{r}']=(H+b.replace('@',v)+pre+dd+f'template <class T> concept C = {cc};\nnamespace legacy {{ }}\nnamespace acme {{ inline constexpr int hit(const K<int>&) {{ return 1; }} }}\n','namespace legacy { struct E { int v; }; }\nstatic_assert(C<legacy::E>);\n'+m)
if __name__=='__main__': print(len(P))
