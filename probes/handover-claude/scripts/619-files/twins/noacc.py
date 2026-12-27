"""no-account: HOST (a check Kiln keeps without an account) x USE (how the name is used) x CAND (what the destination adds) x SEE (who sees the effect). The check stays satisfied on both sides unless CAND is `flip`."""
P={}
M='''struct Tag { friend constexpr int flag(Tag); };
template <class T> struct Inj { friend constexpr int flag(Tag) { return 1; } };
inline int n = 7;
template <class T> struct Reg { static const int v; };
template <class T> const int Reg<T>::v = (n = 50);
template <class T> constexpr int f(bool b) { if (b) return *&Reg<T>::v; return 1; }
struct B { };
constexpr int hit(const B&) { return 1; }
template <class T> struct Tr { static constexpr int value = 1; };
'''
H={ # host: (declaration, use). REQ sees the type TT and builds a value from it
'auto':('int h(auto t) requires (REQ) { return 0; }\n','int x = h(legacy::E{});\n','decltype(t)'),
'member':('template <class T> struct S { int h(auto) requires (REQ) { return 0; } };\n','int x = S<legacy::E>().h(1);\n','T'),
'lambda':('template <class T> int w(T t) { return [](T) requires (REQ) { return 0; }(t); }\n','int x = w(legacy::E{});\n','T'),
'lamauto':('template <class T> auto w(T t) { return [](T) requires (REQ) { return 0; }(t); }\n','int x = w(legacy::E{});\n','T'),
'lamvar':('template <class T> struct V { static constexpr auto l = [](T) requires (REQ) { return 0; }; };\n','constexpr int x = V<legacy::E>::l(legacy::E{});\n','T'),
'guide':('template <class T> struct G { template <class U> G(U) { } };\ntemplate <class T> G(T, int) -> G<int>;\ntemplate <class T> requires (REQ) G(T) -> G<int>;\n','using X = decltype(G(legacy::E{}));\n','T'),
'eq':('template <class T> struct Q { int v; bool operator<=>(const Q&) const requires (REQ) = default; };\n','bool x = Q<legacy::E>{} == Q<legacy::E>{};\n','T'),
}
U={'call':'requires { hit(TT{}); }','size':'sizeof(hit(TT{})) == sizeof(int)','value':'hit(TT{}) == 1','noexc':'noexcept(hit(TT{})) || true','nested':'requires { requires sizeof(hit(TT{})) == 4; }'}
K={ # what the destination's namespace adds
'ctl':'template <class T> constexpr int hit(const T&) { return 1; }',
'inj_body':'template <class T> constexpr int hit(const T&) { return sizeof(Inj<T>) > 0; }',
'inj_auto':'template <class T> constexpr auto hit(const T&) { return int(sizeof(Inj<T>) > 0); }',
'inj_ret':'template <class T, int = sizeof(Inj<T>)> constexpr int hit(const T&) { return 1; }',
'inj_conv':'constexpr int hit(const Inj<int>&) { return 1; }',
'reg_auto':'template <class T> constexpr auto hit(const T&) { return f<T>(false); }',
}
O={ # observer
'init':'extern int late; int look() { return late; }\nint early = look();\nint late = flag(Tag{});\nint z = sizeof(Inj<ZZ>);\nint main() { return early == 0 ? 7 : 50; }\n',
'reg':'int main() { return n; }\n',
}
for h,(d,u,tt) in H.items():
    for un,ue in U.items():
        for k,c in K.items():
            o='reg' if k.startswith('reg') else 'init'
            r=ue.replace('TT',tt)
            P[f'{h}_{un}_{k}']=(M+d.replace('REQ',r)+'namespace legacy { }\nnamespace acme { %s }\n'%c,'namespace legacy { struct E : B { int v; }; }\n'+u.replace('REQ',r)+O[o].replace('ZZ','int' if k in('inj_conv','ctl') else 'legacy::E'))
