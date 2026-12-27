"""inner8.py: NO failed lookup anywhere. `touch(E)` picks the fallback `touch(...)` in both images; after the move acme::touch(const K<int>&) is looked at and rejected, which instantiates K<int> earlier.
name = carrier-charge-observer-wrong|right"""
OBS={
'sm':('''inline int n = 7;
template <class T> struct St { static int v; };
template <class T> int St<T>::v = (n = sizeof(T) == 4 ? 7 : @);
template <class T> struct K { char c[&St<T>::v ? 1 : 2]; };
''','int *b = &St<long>::v;\nint *a = &St<int>::v;\nint z = sizeof(K<int>);\nint main() { return n; }\n'),
# no start-up order: is the friend already defined at this place
'bcp':('''struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
''','constexpr int seen = __builtin_constant_p(flag(Tag{})) ? @ : 7;\nint z = sizeof(K<int>);\nint main() { return seen; }\n'),
'bcparr':('''struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
''','int arr[__builtin_constant_p(flag(Tag{})) ? @ : 7];\nint z = sizeof(K<int>);\nint main() { return sizeof(arr) / sizeof(int); }\n'),
'fold':('''struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
''','static const int cs = __builtin_constant_p(flag(Tag{}));\nint z = sizeof(K<int>);\nint main() { return cs ? @ : 7; }\n'),
'noex':('''struct Tag { };
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int flag(...);
''','constexpr int seen = sizeof(int) == 4 && noexcept(flag(Tag{})) ? 7 : 7;\nint z = sizeof(K<int>);\nint main() { return seen; }\n'),
}
F='int touch(...);\nnamespace acme { int touch(const K<int>&); }\n'
VT='namespace legacy { struct E { int v; }; }\n'
CH17='template <class T> constexpr bool empty() { return __is_empty(T); }\n'
# carrier: (dep part, text after E); %s = the charge (true expression or nothing)
CAR={
'direct':('','static_assert(sizeof(touch(legacy::E{})) == 4);\n'),
'fn':('template <class T> constexpr int f() { return %ssizeof(touch(T{})); }\n','static_assert(f<legacy::E>() == 4);\n'),
'fnq':('template <class T> int f() { return %ssizeof(touch(T{})); }\n','int y = f<legacy::E>();\n'),
'cls':('template <class T> struct Cc { static constexpr int k = %ssizeof(touch(T{})); };\n','static_assert(Cc<legacy::E>::k == 4);\n'),
'clsarr':('template <class T> struct Cc { char k[%ssizeof(touch(T{}))]; };\n','static_assert(sizeof(Cc<legacy::E>) == 4);\n'),
'var':('template <class T> constexpr int vv = %ssizeof(touch(T{}));\n','static_assert(vv<legacy::E> == 4);\n'),
'def':('template <class T, int = %ssizeof(touch(T{}))> int g(T) { return 1; }\n','int y = g(legacy::E{});\n'),
'dty':('template <class T> auto g(T t) -> decltype(%stouch(t)) { return 1; }\n','int y = g(legacy::E{});\n'),
'defbad':('struct W { template <class U, int = %ssizeof(touch(U{})), class = typename U::nope> W(U); };\nint hit(W);\nint hit(...);\ntemplate <class T> constexpr int f() { return sizeof(hit(T{})); }\n','static_assert(f<legacy::E>() == 4);\n'),
'conc':('template <class T> concept C = %ssizeof(touch(T{})) == 4;\n','static_assert(C<legacy::E>);\n'),
'concreq':('template <class T> concept C = %srequires (T t) { touch(t); };\n','static_assert(C<legacy::E>);\n'),
}
CHG={'n':{'':''},'e':{'':'!empty<%s>() * '}}
P={}
for o,(b,m) in OBS.items():
    for c,(d,u) in CAR.items():
        for g in 'ne':
            if c=='direct' and g=='e': continue
            T='U' if c=='defbad' else 'T'; ch=''
            if g=='e': ch={'dty':f'!empty<{T}>() * ','conc':f'!empty<{T}>() && ','concreq':f'!empty<{T}>() && '}.get(c,f'!empty<{T}>() * ')
            dd=d.replace('%s',ch)
            for r,v in(('wrong','50'),('right','7')):
                P[f'{c}-{g}-{o}-{r}']=(b.replace('@',v)+F+(CH17 if g=='e' else '')+dd,VT+u+m.replace('@',v))
if __name__=='__main__': print(len(P))
