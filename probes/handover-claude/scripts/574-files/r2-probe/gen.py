import pathlib,shutil
root=pathlib.Path("/tmp/w574/probe/cases")
DEP='''#pragma once
namespace legacy {
struct B { static constexpr int k() { return 4; } };
struct S : B {};
namespace detail { inline constexpr int inner = 4; }
namespace n1 { struct E { char c[1]; }; }
}
#define DEPK() B::k()
#define DEPS() S
namespace legacy { template <class T> int call(const T &t) { return hook(t); } }
'''
AP="// apart\n// apart\n"
F="stay legacy::f\n"
def case(name,exp,files,policy=F):
    d=root/name
    if d.exists(): shutil.rmtree(d)
    (d/"dep").mkdir(parents=True); (d/"dep/dep.h").write_text(DEP)
    (d/"expect").write_text(str(exp)); (d/"policy").write_text(policy)
    for n,t in files.items():
        (d/n).write_text(('#pragma once\n' if n.endswith('.h') else '')+'#include "dep/dep.h"\n'+t)
D1,D2="using namespace detail;","using namespace n1;"
D3="using namespace third;"
TH="namespace third { struct G { char c[3]; }; }\n"
def ns(*x): return "namespace legacy { "+" ".join(x)+" }\n"
f="int f() { return 0; }"
M="int main() { return legacy::m(); }\n"
E2="struct E { char c[2]; };\n"
case("c01-chain2",1,{"a.cpp":AP.join([ns(f,D1),ns(D1,D2),ns(D2,"int m() { return sizeof(E); }")])+M})
case("c02-chain3",3,{"a.cpp":TH+AP.join([ns(f,D1),ns(D1,D2),ns(D2,D3),ns(D3,"int m() { return sizeof(G); }")])+M})
case("c03-chain3-reversed",3,{"a.cpp":TH+"namespace legacy { int m(); }\n"+AP.join(["",ns(D3,"int e() { return sizeof(G); }"),ns(D2,D3),ns(D1,D2),ns(f,D1),ns("int m() { return e(); }")])+M})
case("c04-chain2-files",1,{"a.cpp":ns(f,D1)+"int g();\nint main() { return g(); }\n","b.cpp":ns(D1,D2),"c.cpp":E2+ns(D2,"int m() { return sizeof(E); }")+"int g() { return legacy::m(); }\n"})
case("c05-chain3-files",3,{"a.cpp":ns(f,D1)+"int g();\nint main() { return g(); }\n","b.cpp":ns(D1,D2),"c.cpp":TH+ns(D2,D3),"d.cpp":TH+ns(D3,"int m() { return sizeof(G); }")+"int g() { return legacy::m(); }\n"})
case("c06-chain-header",1,{"h.h":ns(D1,D2),"a.cpp":'#include "h.h"\n'+ns(f,D1)+"int g();\nint main() { return g(); }\n","b.cpp":'#include "h.h"\n'+E2.replace("struct E","struct E2")+ns(D2,"int m() { return sizeof(E); }")+"int g() { return legacy::m(); }\n"})
case("c07-tie-keeps-an-assert",0,{"a.cpp":ns(f,D1)+AP+ns(D1,"static_assert(true);")+"int main() { return 0; }\n","b.cpp":ns("static_assert(true);")+AP+ns("int elsewhere() { return 0; }")})
case("c08-tie-fanout",1,{"a.cpp":TH+AP.join([ns(f,D1),ns(D1,D2,D3),ns(D2),ns(D3),ns("int m() { return sizeof(E); }")])+M})
case("c09-chain-nested-ns",1,{"a.cpp":AP.join([ns(f,D1),ns(D1,"namespace sub { using namespace n1; }"),ns("namespace sub { using namespace n1; int s() { return sizeof(E); } }"),ns("int m() { return sub::s(); }")])+M})
case("c10-chain-then-both-stay",1,{"a.cpp":AP.join([ns(f,D1,D2),ns(D1,D2),ns(D2,"int m() { return sizeof(E); }")])+M})
case("c11-chain-mover-between",1,{"a.cpp":E2+AP.join([ns(f,D1),ns(D1,"int p() { return 0; }",D2),ns(D2,"int m() { return sizeof(E); }")])+M})
case("c12-chain-definition-elsewhere",1,{"a.cpp":ns(f,D1)+"int g();\nint main() { return g(); }\n","b.cpp":ns(D1,D2,)+AP+ns("int m();"),"c.cpp":E2+ns(D2,"int m() { return sizeof(E); }")+"int g() { return legacy::m(); }\n"})
# shared header
A="static_assert(true);"
g="int g();\nint main() { return g(); }\n"
inc='#include "h.h"\n'
case("h01-assert-hdr-moves",4,{"h.h":ns(A)+AP+ns("inline int shared() { return 4; }"),"a.cpp":inc+ns(f,A)+g,"b.cpp":inc+ns("int elsewhere() { return shared(); }")+"int g() { return legacy::elsewhere(); }\n"})
case("h02-dir-hdr-moves",4,{"h.h":ns(D1)+AP+ns("inline int shared() { return inner; }"),"a.cpp":inc+ns(f,D1)+g,"b.cpp":inc+ns("int elsewhere() { return shared() + inner - 4; }")+"int g() { return legacy::elsewhere(); }\n"})
case("h03-assert-hdr-stays",4,{"h.h":ns("inline int f() { return 0; }",A)+AP+ns("inline int shared() { return 4; }"),"a.cpp":inc+ns(A)+AP+ns("int other() { return 0; }")+g,"b.cpp":inc+ns(A,"int elsewhere() { return shared(); }")+"int g() { return legacy::elsewhere(); }\n"})
case("h04-dir-hdr-stays",4,{"h.h":ns("inline int f() { return 0; }",D1)+AP+ns("inline int shared() { return inner; }"),"a.cpp":inc+g,"b.cpp":inc+ns(D1,"int elsewhere() { return shared() + inner - 4; }")+"int g() { return legacy::elsewhere(); }\n"})
case("h05-dir-hdr-decl-def",4,{"h.h":ns(D1)+AP+ns("int shared();"),"a.cpp":inc+ns(f,D1)+"int main() { return legacy::shared(); }\n","b.cpp":inc+ns("int shared() { return inner; }")})
case("h06-dir-hdr-inside-mover",4,{"h.h":ns(D1,"int shared();"),"a.cpp":inc+ns(f,D1)+"int main() { return legacy::shared(); }\n","b.cpp":inc+ns("int shared() { return inner; }")})
case("h07-dir-hdr-global-other",1,{"h.h":E2+ns(D2)+AP+ns("int shared();"),"a.cpp":inc+ns(f,D2)+"int main() { return legacy::shared(); }\n","b.cpp":inc+ns("int shared() { return sizeof(E); }")})
case("h08-dir-hdr-one-includer-stays-unread",4,{"h.h":ns(D1)+AP+ns("int shared();"),"a.cpp":ns(f,D1)+"int g();\nint main() { return g(); }\n","b.cpp":inc+ns("int shared() { return inner; }")+"int g() { return legacy::shared(); }\n"})
# F1 family
LB='namespace legacy {\nextern "C++" {\nusing namespace detail;\nint w() { return inner; }\n}\n}\n'
fa=ns(f,D1)+g
C="namespace legacy { int w(); }\nint g() { return legacy::w(); }\n"
case("f01-linkage",4,{"a.cpp":fa,"b.cpp":LB,"c.cpp":C})
case("f02-linkage-c",4,{"a.cpp":fa,"b.cpp":LB.replace("C++","C"),"c.cpp":C.replace("int w()",'extern "C" int w()',1)})
case("f03-linkage-chain",4,{"a.cpp":fa,"d.cpp":ns(D1,D2),"b.cpp":LB.replace(D1,D2).replace("inner","sizeof(E) + 3"),"c.cpp":C})
case("f04-linkage-header-decl",4,{"h.h":"namespace legacy { int w(); }\n","a.cpp":fa,"b.cpp":inc+LB,"c.cpp":inc+"int g() { return legacy::w(); }\n"})
# F3
Q="namespace legacy { enum class Q { q0, q1 }; }\n"
ue="namespace legacy { int f() { return 0; } using enum Q; int fa() { return (int)q1; } }\n"
case("e01-using-enum",1,{"a.cpp":Q+AP+ue+"int main() { return legacy::fa(); }\n"},F+"stay legacy::fa\n")

case("c13-chain-two-stayers-meet",1,{"a.cpp":AP.join([ns(f,D1),ns(D1,D2),ns(D2,"int m() { return sizeof(E); }")])+M,"b.cpp":ns("int f2() { return 0; }",D2)},F+"stay legacy::f2\n")
case("c14-chain-ends-on-a-tie-made-earlier",1,{"a.cpp":AP.join([ns(f,D1),ns(D1,D2),ns(D2,D1),ns(D1,"int m() { return sizeof(E); }")]).replace("using namespace detail; int m()","using namespace detail; using namespace n1; int m()")+M})
case("c15-chain-local-unnamed-ns",1,{"a.cpp":AP.join([ns(f,D1),ns(D1,"namespace { using namespace n1; }"),ns("namespace { using namespace n1; int s() { return sizeof(E); } }"),ns("int m() { return s(); }")])+M,"b.cpp":ns("namespace { using namespace n1; }")+AP+ns("int elsewhere() { return 0; }")})
case("c16-header-chain-in-header-only",1,{"h.h":AP.join([ns("inline int f() { return 0; }",D1),ns(D1,D2),ns(D2)]),"a.cpp":'#include "h.h"\n'+g,"b.cpp":'#include "h.h"\n'+ns("int m() { return sizeof(E); }")+"int g() { return legacy::m(); }\n"})
# Interaction with WP-571: a split repaired by a pin, and a `stale` reader of an unnamed key.
AS="static_assert(true);"
def withx(name,base,extra,policy=F): 
    case(name,4,{**base,**extra},policy)
one={"a.cpp":fa,"b.cpp":LB,"c.cpp":C}
ab={"x.cpp":ns("int x1() { return 0; }",AS),"y.cpp":ns(AS)+AP+ns("int y1() { return 0; }")}
PX=F+"stay legacy::x1\n"
withx("i1-split-alone",one,{})
withx("i2-split-and-assert",one,ab,PX)
case("i3-assert-alone",0,{**ab,"m.cpp":"int main() { return 0; }\n"},"stay legacy::x1\n")
withx("i4-split-and-directive",one,{"x.cpp":ns("int x1() { return 0; }",D2),"y.cpp":ns(D2)+AP+ns("int y1() { return 0; }")},PX)
case("i5-split-and-assert-same-files",4,{"a.cpp":ns(f,D1,AS)+g,"b.cpp":LB,"c.cpp":ns(AS)+AP+C})
# TU-local twins: one name, one file keeps, the other moves (stale kept_via) beside a split
withx("i6-split-and-static-twins",one,{"x.cpp":ns("static int e() { return DEPK(); } int x1() { return e(); }"),"y.cpp":ns("static int e() { return 3; } int y1() { return e(); }")})
# A withdrawn copy (its reader `stale`) beside a split
withx("i7-split-and-withdrawn-directive",one,{"x.cpp":ns("int x1() { return DEPK(); }",D2),"y.cpp":ns(D2)+AP+ns("int y1() { return 0; }")})
# WP-571's first shape: a stringized definition, with an assert on two sides
# Refusals no tie causes
P2=F+"stay legacy::st\n"
case("q1-policy-stay-in-linkage-block",4,{"a.cpp":ns(f)+g,"b.cpp":'namespace legacy {\nextern "C++" {\nint st() { return 0; }\nint w() { return 4; }\n}\n}\n',"c.cpp":C},P2)
case("q2-unkeyed-directive",4,{"a.cpp":"int g();\nnamespace legacy { int w(); }\nint main() { return legacy::w(); }\n","h1.h":"namespace ext { inline int k(long) { return 4; } }\ninline int k(...) { return 2; }\n","b.cpp":'#include "h1.h"\n'+ns("using namespace ext; int w() { return k(0); }")})
case("q3-policy-stay-in-macro-body",4,{"b.cpp":"#define TWO int st() { return 0; } int w() { return 4; }\nnamespace legacy { TWO }\n","c.cpp":C+"int main() { return g(); }\n"},P2)
case("q2-unkeyed-directive",4,{"a.cpp":"namespace legacy { int w(); }\nint main() { return legacy::w(); }\n","h1.h":"namespace ext { inline int k(long) { return 4; } }\ninline int k(...) { return 2; }\n","b.cpp":'#include "h1.h"\n'+ns("using namespace ext; int w() { return k(0); }")},"")
case("q3-policy-stay-in-macro-body",4,{"b.cpp":"#define TWO int st() { return 0; } int w() { return 4; }\nnamespace legacy { TWO }\n","c.cpp":C+"int main() { return g(); }\n"},"stay legacy::st\n")
case("i9-directive-alone",0,{"x.cpp":ns("int x1() { return 0; }",D2),"y.cpp":ns(D2)+AP+ns("int y1() { return 0; }"),"m.cpp":"int main() { return 0; }\n"},"stay legacy::x1\n")
SK="#ifdef NEVER\nnamespace legacy { int hidden(); }\n#endif\n"
withx("i8-split-and-skipped-group",one,{"y.cpp":SK+ns("int y1() { return 0; }")})
withx("i8b-split-and-skipped-owned-macro",one,{"y.cpp":"#define OWNED 0\n#if OWNED\nnamespace legacy { int hidden(); }\n#endif\n"+ns("int y1() { return 0; }")+"\n#define NM legacy\n#if defined(NM) && 0\nnamespace NM { int h2(); }\n#endif\n"})
case("i8c-skipped-group-alone",0,{"y.cpp":SK+ns("int y1() { return 0; }"),"m.cpp":"int main() { return 0; }\n"},"")
OB={"y.cpp":'#define OWN 1\n#include "dep/observe.h"\n'+ns("int y1() { return 0; }")}
withx("i8-split-and-skipped-group",one,OB)
case("i8c-skipped-group-alone",0,{**OB,"m.cpp":"int main() { return 0; }\n"},"")
for n in ("i8-split-and-skipped-group","i8c-skipped-group-alone"): (root/n/"dep/observe.h").write_text('#ifndef OWN\n#include "missing.h"\n#endif\n')
OC={"y.cpp":'#include "dep/observe.h"\n'+ns("int y1() { return 0; }",AS),"x.cpp":ns("int x1() { return 0; }")}
case("i8d-split-and-open-configuration",4,{**one,**OC})
case("i8e-open-configuration-alone",0,{**OC,"m.cpp":"int main() { return 0; }\n"},"")
for n in ("i8d-split-and-open-configuration","i8e-open-configuration-alone"): (root/n/"dep/observe.h").write_text('#ifdef NOPE\n#include "missing.h"\n#endif\n')
