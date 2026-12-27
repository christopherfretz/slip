"""inner11.py: the friend seen by __builtin_constant_p inside bodies that are evaluated later."""
G='struct Tag { };\nconstexpr int flag(Tag);\ntemplate <class T> struct K { friend constexpr int flag(Tag) { return 1; } };\nint touch(...);\nnamespace acme { int touch(const K<int>&); }\n'
E='namespace legacy { struct E { int v; }; }\nstatic_assert(sizeof(touch(legacy::E{})) == 4);\n'
Z='int z = sizeof(K<int>);\n'; B='__builtin_constant_p(flag(Tag{}))'
O={
'lam':('inline auto g = [] { return %s; };\n','int main() { constexpr int c = g(); return c ? @ : 7; }\n'),
'lamrun':('inline auto g = [] { return %s; };\n','int main() { return g() ? @ : 7; }\n'),
'lamret':('inline auto g = [] { return %s ? @ : 7; };\n','int main() { return g(); }\n'),
'lamin':('inline int h() { auto g = [] { return %s; }; return g() ? @ : 7; }\n','int main() { return h(); }\n'),
'lamce':('inline auto g = [] { constexpr int c = %s; return c; };\n','int main() { return g() ? @ : 7; }\n'),
'lamif':('inline auto g = [] { if constexpr (%s) return @; else return 7; };\n','int main() { return g(); }\n'),
'lamarr':('inline auto g = [] { char c[%s ? 2 : 1]; return sizeof(c); };\n','int main() { return g() == 2 ? @ : 7; }\n'),
'lamcase':('inline auto g = [](int x) { switch (x) { case %s: return 7; default: return @; } };\n','int main() { return g(0); }\n'),
'lamgen':('inline auto g = [](auto) { constexpr int c = %s; return c; };\nint e = g(1);\n','int main() { return g(1) ? @ : 7; }\n'),
'cefn':('constexpr int g() { return %s; }\n','int main() { constexpr int c = g(); return c ? @ : 7; }\n'),
'cefnrun':('constexpr int g() { return %s; }\n','int main() { return g() ? @ : 7; }\n'),
'fn':('inline int g() { return %s ? @ : 7; }\n','int main() { return g(); }\n'),
'mem':('struct M { static constexpr int g() { return %s; } };\n','int main() { constexpr int c = M::g(); return c ? @ : 7; }\n'),
'nsdmi':('struct M { int g = %s; };\n','int main() { return M{}.g ? @ : 7; }\n'),
'dflt':('inline int g(int x = %s) { return x; }\n','int main() { return g() ? @ : 7; }\n'),
'tfn':('template <class> constexpr int g() { return %s; }\ntemplate int g<int>();\n','int main() { constexpr int c = g<int>(); return c ? @ : 7; }\n'),
'attr':('inline int g() { return 1; }\nalignas(%s ? 64 : 1) inline char al = 0;\n','int main() { return alignof(al) == 64 ? @ : 7; }\n'),
'asmn':('extern "C" int s1() { return 7; }\nextern "C" int s2() { return @; }\ninline int (*const pf)() = %s ? s2 : s1;\n','int main() { return pf(); }\n'),
'lamdef':('inline auto g = [](int x = %s) { return x; };\n','int main() { return g() ? @ : 7; }\n'),
'laminit':('inline auto g = [x = %s] { return x; };\n','int main() { return g() ? @ : 7; }\n'),
}
P={}
for o,(a,m) in O.items():
    for r,v in(('wrong','50'),('right','7')): P[f'{o}-{r}']=(G,E+(a.replace('%s',B)+Z+m).replace('@',v))
if __name__=='__main__': print(len(P))
