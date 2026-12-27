"""inner9.py: more observers without start-up order (as inner8: no failed lookup)."""
import inner8
G='struct Tag { };\nconstexpr int flag(Tag);\ntemplate <class T> struct K { friend constexpr int flag(Tag) { return 1; } };\n'
Z='int z = sizeof(K<int>);\n'; B='__builtin_constant_p(flag(Tag{}))'
O={
'ifc':(G,'inline int g() { if constexpr (%s) return @; else return 7; }\n'%B+Z+'int main() { return g(); }\n'),
'case':(G,'inline int g(int x) { switch (x) { case %s + 0: return 7; default: return @; } }\n'%B+Z+'int main() { return g(0); }\n'),
'enum':(G,'enum { en = %s };\n'%B+Z+'int main() { return en ? @ : 7; }\n'),
'bits':(G,'struct Bf { unsigned b : %s ? 1 : 3; };\n'%B+Z+'int main() { Bf x{}; x.b = 7; return x.b == 7 ? 7 : @; }\n'),
'align':(G,'struct alignas(%s ? 16 : 8) Al { char c; };\n'%B+Z+'int main() { return sizeof(Al) == 8 ? 7 : @; }\n'),
'local':(G,'inline int g() { constexpr int c = %s; return c ? @ : 7; }\n'%B+Z+'int main() { return g(); }\n'),
'locarr':(G,'inline int g() { char c[%s ? 2 : 1]; return sizeof(c) == 1 ? 7 : @; }\n'%B+Z+'int main() { return g(); }\n'),
'targ':(G+'template <int I> int ta() { return I ? @ : 7; }\n','inline int g() { return ta<%s>(); }\n'%B+Z+'int main() { return g(); }\n'),
'statloc':(G,'inline int g() { static const int c = %s; return c ? @ : 7; }\n'%B+Z+'int main() { return g(); }\n'),
'defa':(G,'template <class T, int I = __builtin_constant_p(flag(T{}))> int ta() { return I ? @ : 7; }\ninline int g() { return ta<Tag>(); }\n'+Z+'int main() { return g(); }\n'),
'vart':(G+'template <class T> constexpr int vt = __builtin_constant_p(flag(T{}));\n','inline int g() { return vt<Tag> ? @ : 7; }\n'+Z+'int main() { return g(); }\n'),
'vartl':(G+'template <class T> constexpr int vt = __builtin_constant_p(flag(T{}));\n','constexpr int early = vt<Tag>;\n'+Z+'int main() { return vt<Tag> ? @ : 7; }\n'),
'fnt':(G+'template <class T> int ft() { constexpr int c = __builtin_constant_p(flag(T{})); return c ? @ : 7; }\n','template int ft<Tag>();\n'+Z+'int main() { return ft<Tag>(); }\n'),
'clst':(G+'template <class T> struct Ct { char c[__builtin_constant_p(flag(T{})) ? 2 : 1]; };\n','int q = sizeof(Ct<Tag>);\n'+Z+'int main() { return sizeof(Ct<Tag>) == 1 ? 7 : @; }\n'),
'det':(G+'template <int> struct In { };\ntemplate <class T, class = In<flag(T{})>> constexpr int det(int) { return @; }\ntemplate <class T> constexpr int det(...) { return 7; }\n','constexpr int d = det<Tag>(0);\n'+Z+'int main() { return d; }\n'),
'section':('int ord = 7;\nint two();\ntemplate <class T> struct K { static int s; char c[2]; friend int two() { return @; } };\n','extern int e;\n'+Z+'int main() { return 7; }\n'),
'tent':('inline int cnt() { static int c = 6; return ++c; }\ntemplate <class T> struct St { __attribute__((constructor)) static void f() { } };\n'+G,Z+'int main() { return 7; }\n'),
'lamb':(G,'inline auto g = [] { return %s; };\n'%B+Z+'int main() { constexpr int c = g(); return c ? @ : 7; }\n'),
'noexf':(G,'inline int g() noexcept(%s) { return 1; }\n'%B+Z+'int main() { return noexcept(g()) ? @ : 7; }\n'),
'expl':(G,'struct Ex { explicit Ex(int) { } };\nstruct Ey { template <class T = Tag, int I = 0> Ey(char (*)[__builtin_constant_p(flag(T{})) ? 2 : 1]) { } };\n'+Z+'int main() { return 7; }\n'),
'inlcount':('template <int N> struct Fl { friend constexpr int cnt(Fl<N>); };\n'+G,'inline int g() { return __builtin_choose_expr(1, 7, @); }\n'+Z+'int main() { return g(); }\n'),
}
P={}
for o,(b,m) in O.items():
    for c in('direct-n','def-e','concreq-e'):
        c0,g=c.split('-')
        dep,pre=inner8.P[f'{c}-sm-right']; i=dep.index('int touch(...)'); j=pre.index('int *b =')
        for r,v in(('wrong','50'),('right','7')): P[f'{c}-{o}-{r}']=(b.replace('@',v)+dep[i:],pre[:j]+m.replace('@',v))
if __name__=='__main__': print(len(P))
