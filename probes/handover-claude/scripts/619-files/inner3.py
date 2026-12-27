"""inner3.py: as inner.py, but the inner key is already charged for one choice in both images (Em<T>::value, initialised by a call of a constexpr function template that asks __is_empty), so the rejected candidate changes only the NUMBER 1 -> 2 in that key."""
import inner
V0='template <class T> constexpr bool empty_v() { return __is_empty(T); }\ntemplate <class T> struct Em { static constexpr bool value = empty_v<T>(); };\n'
X={'cfound':(inner.BX+V0,'(!Em<T>::value && sizeof(hit(dv<T>())) == 4)'),
   'cfound2':(inner.BX+V0,'(sizeof(hit(dv<T>())) == 4 && !Em<T>::value)'),
   'cfoundreq':(inner.BX+V0,'(!Em<T>::value && requires (T t) { hit(t); })'),
   'cfail':(V0,'(!Em<T>::value && !requires (T t) { hit(t); })'),
   'cin':(inner.BX+V0+'template <class T> concept In = !Em<T>::value && requires (T t) { hit(t); };\n','(In<T>)')}
P={}
for i,(d,c) in inner.I.items():
    for x,(pre,e) in X.items():
        if c is None: continue
        dd=d%e if '%s' in d else d; cc=c%e if '%s' in c else c
        for s,(b,m) in inner.S.items():
            for r,v in(('wrong','50'),('right','7')):
                P[f'{i}-{x}-{s}-{r}']=(inner.H+b.replace('@',v)+pre+dd+f'template <class T> concept C = {cc};\nnamespace legacy {{ }}\nnamespace acme {{ inline constexpr int hit(const K<int>&) {{ return 1; }} }}\n','namespace legacy { struct E { int v; }; }\nstatic_assert(C<legacy::E>);\n'+m)
if __name__=='__main__': print(len(P))
