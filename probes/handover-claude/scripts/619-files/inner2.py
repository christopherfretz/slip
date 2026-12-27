"""inner2.py: the programs of inner.py with a value that changes without any code at start-up: a friend that the rejected candidate injects (`fi`), and a partial specialization chosen while a class is incomplete (`ca`). 7 -> 50 (wrong) or 7 (right)."""
import inner
FI='struct Tag { friend constexpr int flag(Tag); };\ntemplate <class T> struct Inj { friend constexpr int flag(Tag) { return 1; } };\ntemplate <class T> struct K { Inj<T> i; };\ntemplate <class T, int N = flag(T{})> constexpr int got(int) { return @; }\ntemplate <class T> constexpr int got(...) { return 7; }\n'
CA='struct Later;\ntemplate <class T, class = void> struct full { static constexpr int value = @; };\ntemplate <class T> struct full<T, decltype(void(sizeof(T)))> { static constexpr int value = 7; };\ntemplate <class T> struct K { char c[full<dep_t<Later, T>>::value]; };\n'.replace('dep_t<Later, T>','typename dep_s<T, Later>::type')
S={'fi':(FI,'constexpr int before = got<Tag>(0);\nconstexpr int zz = sizeof(K<int>);\nint main() { return before; }\n'),
'ca':(CA,'struct Later { };\nconstexpr int zz = sizeof(K<int>);\nint main() { return full<Later>::value; }\n')}
P={}
for i,(d,c) in inner.I.items():
    for x,(pre,e) in inner.X.items():
        if c is None: continue
        dd=d%e if '%s' in d else d; cc=c%e if '%s' in c else c
        for s,(b,m) in S.items():
            for r,v in(('wrong','50'),('right','7')):
                P[f'{i}-{x}-{s}-{r}']=(inner.H+b.replace('@',v)+pre+dd+f'template <class T> concept C = {cc};\nnamespace legacy {{ }}\nnamespace acme {{ inline constexpr int hit(const K<int>&) {{ return 1; }} }}\n','namespace legacy { struct E { int v; }; }\nstatic_assert(C<legacy::E>);\n'+m)
if __name__=='__main__': print(len(P))
