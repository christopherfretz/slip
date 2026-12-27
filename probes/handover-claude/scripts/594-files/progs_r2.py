"""Programs of WP-594 round 2: name -> {file: text}; every *.cpp is a unit."""
P={}
def p(n,m,**x): P[n]={'m.cpp':m,**{k.replace("_","."):v for k,v in x.items()}}
H='#pragma once\nnamespace legacy { struct A { int x; }; int f(); template <class T> int t(T) { return 2; } }\n'
# F6: the finding's program and its variants
p('f6','#include "h.h"\n#define B namespace legacy { } int legacy::f() { return 3; }\nB\nint main() { return legacy::f() - 3; }\n',h_h=H)
p('f6_two','#include "h.h"\n#define B int legacy::f() { return 3; } namespace legacy { } namespace legacy { }\nB\nint main() { return legacy::f() - 3; }\n',h_h=H)
P['f6_inst']={'h.h':H,'m.cpp':'#include "h.h"\n#define B namespace legacy { } template int legacy::t<int>(int);\nB\nint main() { return legacy::f() - 3; }\n','c.cpp':'#include "h.h"\nint legacy::f() { return 3; }\n'}
p('f6_member','#include "h.h"\n#define B namespace legacy { int g(); } template int legacy::t<int>(int); int legacy::f() { return 3; }\nB\nint main() { return legacy::f() - 3; }\n',h_h=H)
p('f6_worse','#include "h.h"\n#define B(N) namespace N { } int N::f() { return 3; }\nB(legacy)\nint main() { return legacy::f() - 3; }\n',h_h=H)
p('f6_worse_full','#include "h.h"\n#define B(N) namespace N { } int legacy::f() { return 3; }\nB(legacy)\nint main() { return legacy::f() - 3; }\n',h_h=H)
p('f6_worse_arg2','#include "h.h"\n#define B(N) namespace legacy { } int N::f() { return 3; }\nB(legacy)\nint main() { return legacy::f() - 3; }\n',h_h=H)
p('f6_worse_mem','#include "h.h"\n#define B(N) namespace N { int g(); } int N::f() { return 3; }\nB(legacy)\nint main() { return legacy::f() - 3; }\n',h_h=H)
p('f6_cls_ool','#define B namespace legacy { struct S { int v; int m(); static int c; }; } int legacy::S::m() { return v; } int legacy::S::c = 4;\nB\nint main() { legacy::S s{4}; return s.m() - legacy::S::c; }\n')
p('f6_cls_hdr','#include "s.h"\n#define B namespace legacy { } int legacy::S::m() { return v; } int legacy::S::c = 4;\nB\nint main() { legacy::S s{4}; return s.m() - legacy::S::c; }\n',s_h='#pragma once\nnamespace legacy { struct S { int v; int m(); static int c; }; }\n')
p('f6_other','#define B namespace legacy { int k() { return 3; } } namespace other { namespace legacy { int g() { return 3; } } }\nB\nint main() { return legacy::k() - other::legacy::g(); }\n')
p('f6_spec','#include "j.h"\n#define B namespace legacy { } template <> int legacy::J<int>::x = 5;\nB\nint main() { return legacy::J<int>::x - 5; }\n',j_h='#pragma once\nnamespace legacy { template <class T> struct J { static T x; }; template <class T> T J<T>::x = 6; }\n')
p('f6_friend','#define B namespace legacy { struct S { friend int fr(S) { return 3; } }; } int use() { return fr(legacy::S()); }\nB\nint main() { return use() - 3; }\n')
# explicit instantiations of a member: Kiln's context is the class
J='#pragma once\nnamespace legacy { template <class T> struct J { static T x; int m() { return 1; } struct I { int i; }; }; template <class T> T J<T>::x = 6; }\n'
JM='int main() { return legacy::J<int>::x - 6; }\n'
p('ei_hdr_plain','#include "j.h"\nnamespace legacy { template int J<int>::x; }\n'+JM,j_h=J)
p('ei_hdr_func','#include "j.h"\nnamespace legacy { template int J<int>::m(); }\n'+JM,j_h=J)
p('ei_hdr_inner','#include "j.h"\nnamespace legacy { template struct J<int>::I; }\n'+JM,j_h=J)
p('ei_hdr_macro','#include "j.h"\n#define I namespace legacy { template int J<int>::x; }\nI\n'+JM,j_h=J)
p('ei_hdr_macro2','#include "j.h"\n#define I namespace legacy { template int J<int>::x; } namespace legacy { int z(); }\nI\n'+JM,j_h=J)
p('ei_hdr_macro3','#include "j.h"\n#define I namespace legacy { int z(); } namespace legacy { template int J<int>::x; }\nI\n'+JM,j_h=J)
p('ei_same_plain','namespace legacy { template <class T> struct J { static T x; }; template <class T> T J<T>::x = 6; }\nnamespace legacy { template int J<int>::x; }\n'+JM)
p('ei_same_two','#define I namespace legacy { template <class T> struct J { static T x; }; template <class T> T J<T>::x = 6; } namespace legacy { template int J<int>::x; }\nI\n'+JM)
p('ei_hdr_stay','#include "j.h"\nnamespace legacy { template int J<int>::x; }\nnamespace legacy { int z() { return 0; } }\n'+JM,j_h=J); P['ei_hdr_stay']['policy']='stay legacy::z\n'
p('ei_hdr_staycls','#include "j.h"\nnamespace legacy { template int J<int>::x;\nint z() { return 0; } }\n'+JM,j_h=J); P['ei_hdr_staycls']['policy']='stay legacy::J\n'
p('ei_ro','#include "dep/j.h"\nnamespace legacy { template int J<int>::x;\nint z() { return 0; } }\n'+JM); P['ei_ro']['dep/j.h']=J; P['ei_ro']['ro']='dep'
p('ei_fn','#include "h.h"\nnamespace legacy { template int t<int>(int); int f() { return 3; } }\nint main() { return legacy::f() - 3; }\n',h_h=H)
p('ei_ft_mem','#include "k.h"\nnamespace legacy { template int K<int>::mf<long>(long); int f() { return 3; } }\nint main() { return legacy::f() - 3; }\n',k_h='#pragma once\nnamespace legacy { template <class T> struct K { template <class U> int mf(U) { return 1; } }; }\n')
p('ei_inline','#include "k.h"\nnamespace legacy { template struct K<int>; }\nint main() { return legacy::K<int>().m() - 1; }\n',k_h='#pragma once\nnamespace legacy { inline namespace v1 { template <class T> struct K { int m() { return 1; } }; } }\n')
p('ei_inline_mem','#include "k.h"\nnamespace legacy { template int K<int>::m(); }\nint main() { return legacy::K<int>().m() - 1; }\n',k_h='#pragma once\nnamespace legacy { inline namespace v1 { template <class T> struct K { int m() { return 1; } }; } }\n')
# F3
p('f3_inst','#define BOTH namespace legacy { template <class T> struct J { static T x; }; template <class T> T J<T>::x = 6; } namespace legacy { struct E { int e; }; }\nBOTH\nnamespace legacy { template int J<int>::x; }\n'+JM)
p('f3_nested','#define B(N) namespace legacy::a { int g(); } namespace N { int z(); }\nB(legacy)\nnamespace legacy::a { int g() { return 1; } }\nint main() { return legacy::a::g() - 1; }\n')
p('f3_twice','#define M namespace legacy { struct S; }\n#define TWICE(x) x x\nTWICE(M)\nnamespace legacy { struct S { int v; }; }\nint main() { return legacy::S{0}.v; }\n')
P['f3_other_file']={'m.cpp':'#define M namespace legacy { int f(); }\nM\nint main() { return legacy::f() - 3; }\n','b.cpp':'namespace legacy { int f() { return 3; } }\n'}
p('f3_one','#define M namespace legacy { int f(); }\nM\nnamespace legacy { int f() { return 3; } }\nint main() { return legacy::f() - 3; }\n')
# F4
F4='#define M namespace legacy { inline int g() { return 1; } }\n#define S(x) S1(x)\n#define S1(x) #x\n'
p('f4',F4+'#define TWICE(x) x namespace other { x }\nTWICE(M)\nint main() { return legacy::g() - other::legacy::g(); }\n')
p('f4_two',F4+'#define TWICE(x) x namespace other { x }\nTWICE(M) namespace q { M }\nint main() { return legacy::g() - other::legacy::g(); }\n')
# F10
F10='#define B(N1) namespace legacy { namespace q2 { inline int dr() { return 5; } } } namespace N1 { using namespace q2; inline int gr() { return dr(); } }\nB(legacy)\nnamespace legacy { inline int w() { return 5; } }\nint main() { return legacy::gr() - legacy::w(); }\n'
p('f10',F10)
# F2
C='struct S { int v; int m(); static int c; };'
U='namespace legacy { '+C+' }\nint main() { legacy::S s{3}; return s.m() + legacy::S::c - 7; }\n'
P['f2_body']={'m.cpp':'#define BOTH namespace legacy { '+C+' } namespace legacy { int S::m() { return v; } int S::c = 4; }\nBOTH\n','b.cpp':U}
P['f2_tail']={'m.cpp':'#define HEAD namespace legacy { '+C+' } namespace legacy {\nHEAD\nint S::m() { return v; }\nint S::c = 4;\n}\n','b.cpp':U}
