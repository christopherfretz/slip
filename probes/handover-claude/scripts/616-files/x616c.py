"""the 19:21 twin: the DEFERRED destructor's own specification differs after the move, and nothing in the program reads it (g() is 7 on both sides).
PROBE[n]: the same text with g() returning the specification: 7 before, 50 after."""
from t616 import H,S,D,R,M as MAIN
P={}; PROBE={}
N='sizeof(f(E{}, 0)) == 1'
MM='struct M7 { ~M7() noexcept('+N+') { } };\n'; Z='template<class T> struct Z { ~Z() noexcept(sizeof(f(T{}, 0)) == 1) { } };\n'
G='int g() { struct L%s; L* p = nullptr; (void)p; return 7; }\n'
U={
'd_member':MM+G%' { M7 m; ~L() = default; }',
'd_base':MM+G%' : M7 { ~L() = default; }',
'd_vbase':MM+G%' : virtual M7 { ~L() = default; }',
'd_array':MM+G%' { M7 m[2]; ~L() = default; }',
'd_deep':MM+'struct W { M7 m; };\n'+G%' { W w; ~L() = default; }',
'd_deep_dflt':MM+'struct W { M7 m; ~W() = default; };\n'+G%' { W w; ~L() = default; }',
'd_local':'int g() { struct M7 { ~M7() noexcept('+N+') { } }; struct L { M7 m; ~L() = default; }; L* p = nullptr; (void)p; return 7; }\n',
'd_type':'struct A0 { ~A0() { } }; struct A1 { ~A1() noexcept(false) { } };\ntemplate<bool B> struct C { using t = A0; }; template<> struct C<false> { using t = A1; };\n'+G%(' { C<'+N+'>::t m; ~L() = default; }'),
'd_written':G%(' { M0 m; ~L() noexcept('+N+') { } }'),
'd_tmpl_needed':Z+'void u() { Z<E> z; }\n'+G%' { Z<E> m; ~L() = default; }',
'd_tmpl_unneeded':Z+G%' { Z<E> m; ~L() = default; }',
'd_tmpl_unneeded_base':Z+G%' : Z<E> { ~L() = default; }',
'd_tmpl_holds':MM+'template<class T> struct Z2 { M7 m; };\n'+G%' { Z2<int> m; ~L() = default; }',
'd_in_tmpl':MM+'template<class T> int h(T) { struct L { M7 m; ~L() = default; }; L* p = nullptr; (void)p; return 7; }\nint g() { return h(1); }\n',
'd_in_tmpl_dep':Z+'template<class T> int h(T) { struct L { Z<T> m; ~L() = default; }; L* p = nullptr; (void)p; return 7; }\nint g() { return h(E{}); }\n',
}
for n,u in U.items():
    v=H+u+MAIN; P[n]=(R,{'a.cpp':v}); PROBE[n]=v.replace('(void)p; return 7;','return noexcept(p->~L()) ? 7 : 50;'); assert PROBE[n]!=v
    P[n+'.r']=(R,{'a.cpp':v.replace('int f(const msys::E&, int);','int k(const msys::E&, int);')}); PROBE[n+'.r']=PROBE[n].replace('int f(const msys::E&, int);','int k(const msys::E&, int);')
